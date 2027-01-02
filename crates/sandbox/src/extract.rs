//! Unpacking the embedded archives into the install root.
//!
//! The engine loads what they hold as native code, so an extraction is compared
//! with the archive byte for byte before it is used, and replaced when it
//! differs.

use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use tar::{Archive, EntryType};

/// Where an extracted runtime lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeFiles {
    /// The precompiled runtime.
    pub runtime: PathBuf,
    /// The Python standard library.
    pub stdlib: PathBuf,
    /// Packages shipped with the runtime.
    pub site_packages: PathBuf,
    /// A folder with nothing in it.
    pub empty: PathBuf,
}

/// Where the extracted shell lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellFiles {
    /// The precompiled shell.
    pub shell: PathBuf,
    /// A folder with one precompiled `<name>.cwasm` per command.
    pub commands: PathBuf,
    /// The licences of the shell and its commands.
    pub notices: PathBuf,
}

/// [`extract`] the Python runtime.
pub fn extract_runtime(archive: &[u8], install_root: &Path) -> Result<RuntimeFiles> {
    let (base, dir) = extract(archive, install_root)?;
    let empty = base.join("empty");
    private_dir(&empty)?;

    Ok(RuntimeFiles {
        runtime: dir.join("runtime.cwasm"),
        stdlib: dir.join("python-stdlib"),
        site_packages: dir.join("site-packages"),
        empty,
    })
}

/// [`extract`] the shell and its commands.
pub fn extract_shell(archive: &[u8], install_root: &Path) -> Result<ShellFiles> {
    let (_, dir) = extract(archive, install_root)?;

    Ok(ShellFiles {
        shell: dir.join("shell.cwasm"),
        commands: dir.join("commands"),
        notices: dir.join("THIRD-PARTY-NOTICES.md"),
    })
}

/// Unpack `archive` into `<install_root>/cache/sandbox/<hash of the archive>/`,
/// readable only by the current user, and return the cache folder and that one.
/// An extraction that still matches the archive is reused. Blocks; safe to call
/// from several processes at once.
fn extract(archive: &[u8], install_root: &Path) -> Result<(PathBuf, PathBuf)> {
    let base = install_root.join("cache").join("sandbox");
    private_dir(&base)?;

    // One extractor at a time across processes, released on drop.
    let lock = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(base.join(".lock"))
        .context("opening the sandbox cache lock")?;
    lock.lock().context("locking the sandbox cache")?;

    let dir = base.join(hex::encode(Sha256::digest(archive)));
    if matches(archive, &dir)? {
        private_dir(&dir)?;
    } else {
        // Renamed into place whole, so a crash never leaves a partial `dir`.
        let staging = base.join(".staging");
        remove(&staging)?;
        unpack(archive, &staging)?;
        remove(&dir)?;
        fs::rename(&staging, &dir)
            .with_context(|| format!("moving the extraction to {}", dir.display()))?;
    }

    Ok((base, dir))
}

/// The text of the file `name` in `archive`, if it holds one.
pub(crate) fn read_text(archive: &[u8], name: &str) -> Result<Option<String>> {
    let mut text = None;
    for_each_file(archive, |path, content, _| {
        if path != Path::new(name) {
            return Ok(true);
        }
        let mut found = String::new();
        content.read_to_string(&mut found)?;
        text = Some(found);
        Ok(false)
    })?;
    Ok(text)
}

/// Create `dir` and its parents, and restrict `dir` to its owner.
fn private_dir(dir: &Path) -> Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .and_then(|()| fs::set_permissions(dir, Permissions::from_mode(0o700)))
        .with_context(|| format!("creating {}", dir.display()))
}

/// Delete whatever is at `path`, without following a link.
fn remove(path: &Path) -> Result<()> {
    let removed = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    };
    removed.with_context(|| format!("removing {}", path.display()))
}

/// Call `visit` with the relative path and content of every file in `archive`.
/// Stops early, returning `false`, when `visit` does.
fn for_each_file(
    archive: &[u8],
    mut visit: impl FnMut(&Path, &mut dyn Read, u64) -> Result<bool>,
) -> Result<bool> {
    let decoder = zstd::Decoder::new(archive).context("reading the sandbox archive")?;
    let mut archive = Archive::new(decoder);
    for entry in archive.entries().context("reading the sandbox archive")? {
        let mut entry = entry.context("reading the sandbox archive")?;
        let path = entry.path()?.into_owned();
        if !path.components().all(|c| matches!(c, Component::Normal(_))) {
            bail!("unsafe path in the sandbox archive: {}", path.display());
        }
        match entry.header().entry_type() {
            EntryType::Directory => {}
            EntryType::Regular => {
                let size = entry.size();
                if !visit(&path, &mut entry, size)? {
                    return Ok(false);
                }
            }
            other => bail!("unexpected {other:?} in the sandbox archive"),
        }
    }
    Ok(true)
}

fn unpack(archive: &[u8], dir: &Path) -> Result<()> {
    private_dir(dir)?;
    for_each_file(archive, |path, content, _| {
        let target = dir.join(path);
        if let Some(parent) = target.parent() {
            private_dir(parent)?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&target)
            .with_context(|| format!("creating {}", target.display()))?;
        io::copy(content, &mut file).with_context(|| format!("writing {}", target.display()))?;
        Ok(true)
    })?;
    Ok(())
}

/// Whether `dir` holds exactly the files of `archive`.
fn matches(archive: &[u8], dir: &Path) -> Result<bool> {
    if !fs::symlink_metadata(dir).is_ok_and(|metadata| metadata.is_dir()) {
        return Ok(false);
    }
    let mut expected = 0;
    let mut content = Vec::new();
    let mut found = Vec::new();
    let all_present = for_each_file(archive, |path, packed, size| {
        expected += 1;
        let target = dir.join(path);
        let same_shape = fs::symlink_metadata(&target)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == size);
        if !same_shape {
            return Ok(false);
        }
        content.clear();
        packed.read_to_end(&mut content)?;
        found.clear();
        File::open(&target)?.read_to_end(&mut found)?;
        Ok(content == found)
    })?;
    // The same number of files means nothing was added.
    Ok(all_present && count_files(dir)? == Some(expected))
}

/// Files under `dir`, or `None` if it holds anything but files and folders.
fn count_files(dir: &Path) -> Result<Option<usize>> {
    let mut count = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_file() {
            count += 1;
        } else if kind.is_dir() {
            match count_files(&entry.path())? {
                Some(nested) => count += nested,
                None => return Ok(None),
            }
        } else {
            return Ok(None);
        }
    }
    Ok(Some(count))
}
