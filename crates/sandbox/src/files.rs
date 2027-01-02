//! The files a run sees: an empty scratch store, and the Python library.
//!
//! Both are served from memory through [`Bounded`], which makes up for what
//! `eryx-vfs` 0.15.0 lets a script hold in host memory beyond the limits of its
//! `InMemoryStorage`:
//!
//! - Shrinking a file keeps its allocation, but stops counting it.
//! - Every open listing holds a copy of all its entries. For a host folder the
//!   listing even outlives the folder's place among the open host files, so
//!   the library is not mounted from disk.
//! - Every open file holds a copy of its path, which can be 4096 bytes long.
//!
//! A script can hold about 100,000 listings and files open, the engine's limit
//! on handles. Check whether this is still needed when `eryx` is updated.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use anyhow::{Context, Result};
use async_trait::async_trait;
use eryx::vfs::{DirEntry, InMemoryStorage, Metadata, VfsError, VfsResult, VfsStorage};
use eryx::{Sandbox, VolumeMount};
use futures::FutureExt;

/// What the scratch folders hold together.
const MAX_SCRATCH_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SCRATCH_ENTRIES: usize = 1024;
const MAX_PATH_BYTES: usize = 512;
/// What one run may list in all. Nothing tells when a listing is closed.
const MAX_LISTED_BYTES: u64 = 64 * 1024 * 1024;

const STDLIB: &str = "/python-stdlib";
const SITE_PACKAGES: &str = "/site-packages";

/// The Python library, read from disk once and shared by all runs.
pub(crate) struct Library(Arc<InMemoryStorage>);

impl Library {
    pub(crate) fn load(stdlib: &Path, site_packages: &Path) -> Result<Self> {
        let library = InMemoryStorage::with_max_bytes(u64::MAX).with_max_entries(usize::MAX);
        copy_folder(stdlib, STDLIB, &library)?;
        copy_folder(site_packages, SITE_PACKAGES, &library)?;
        Ok(Self(Arc::new(library)))
    }

    /// Give `sandbox`, which is about to run once, the library and empty
    /// scratch folders.
    pub(crate) fn mount_for_run(&self, sandbox: &mut Sandbox) {
        let listed = Arc::new(AtomicU64::new(0));
        let bounded = |files: Arc<InMemoryStorage>| {
            Arc::new(Bounded {
                files,
                listed: listed.clone(),
            })
        };
        for folder in [STDLIB, SITE_PACKAGES] {
            sandbox.add_volume(VolumeMount::read_only_storage(
                folder,
                bounded(self.0.clone()),
            ));
        }
        let scratch = InMemoryStorage::with_max_bytes(MAX_SCRATCH_BYTES)
            .with_max_entries(MAX_SCRATCH_ENTRIES);
        sandbox.set_vfs_storage(bounded(Arc::new(scratch)));
    }
}

fn copy_folder(from: &Path, to: &str, library: &InMemoryStorage) -> Result<()> {
    library.mkdir_sync(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let source = entry.path();
        let name = entry.file_name();
        let name = name.to_str().context("a library file name is not UTF-8")?;
        let target = format!("{to}/{name}");
        if entry.file_type()?.is_dir() {
            copy_folder(&source, &target, library)?;
        } else {
            let content =
                fs::read(&source).with_context(|| format!("reading {}", source.display()))?;
            // Nothing else uses the storage yet, so the write never waits,
            // unless tokio makes it: a task's budget is used up by the files.
            tokio::task::unconstrained(library.write(&target, &content))
                .now_or_never()
                .context("the library is in use while it loads")??;
        }
    }
    Ok(())
}

/// Files in memory, bounded in what open handles to them hold as well.
struct Bounded {
    files: Arc<InMemoryStorage>,
    /// Shared by everything one run can list.
    listed: Arc<AtomicU64>,
}

/// Checked when opening as well as when creating: renaming a folder makes the
/// paths below it longer.
fn check_path(path: &str) -> VfsResult<()> {
    if path.len() > MAX_PATH_BYTES {
        return Err(VfsError::NameTooLong(format!(
            "the path is over {MAX_PATH_BYTES} bytes"
        )));
    }
    Ok(())
}

#[async_trait]
impl VfsStorage for Bounded {
    async fn set_size(&self, path: &str, size: u64) -> VfsResult<()> {
        if size >= self.files.stat(path).await?.size {
            return self.files.set_size(path, size).await;
        }
        // Writing a file whole replaces its allocation.
        let kept = self.files.read_at(path, 0, size).await?;
        self.files.write(path, &kept).await
    }

    async fn list(&self, path: &str) -> VfsResult<Vec<DirEntry>> {
        let entries = self.files.list(path).await?;
        // The open listing keeps this allocation and the names.
        let names: usize = entries.iter().map(|entry| entry.name.capacity()).sum();
        let bytes = (entries.capacity() * size_of::<DirEntry>() + names) as u64;
        if self.listed.fetch_add(bytes, Ordering::Relaxed) + bytes > MAX_LISTED_BYTES {
            return Err(VfsError::QuotaExceeded(format!(
                "the run listed more than {MAX_LISTED_BYTES} bytes of folder entries"
            )));
        }
        Ok(entries)
    }

    async fn write(&self, path: &str, data: &[u8]) -> VfsResult<()> {
        check_path(path)?;
        self.files.write(path, data).await
    }

    async fn write_at(&self, path: &str, offset: u64, data: &[u8]) -> VfsResult<()> {
        check_path(path)?;
        self.files.write_at(path, offset, data).await
    }

    async fn append(&self, path: &str, data: &[u8]) -> VfsResult<u64> {
        check_path(path)?;
        self.files.append(path, data).await
    }

    async fn create_file(&self, path: &str, exclusive: bool) -> VfsResult<bool> {
        check_path(path)?;
        self.files.create_file(path, exclusive).await
    }

    async fn mkdir(&self, path: &str) -> VfsResult<()> {
        check_path(path)?;
        self.files.mkdir(path).await
    }

    fn mkdir_sync(&self, path: &str) -> VfsResult<()> {
        check_path(path)?;
        self.files.mkdir_sync(path)
    }

    async fn rename(&self, from: &str, to: &str) -> VfsResult<()> {
        check_path(to)?;
        self.files.rename(from, to).await
    }

    async fn read(&self, path: &str) -> VfsResult<Vec<u8>> {
        self.files.read(path).await
    }

    async fn read_at(&self, path: &str, offset: u64, len: u64) -> VfsResult<Vec<u8>> {
        self.files.read_at(path, offset, len).await
    }

    async fn delete(&self, path: &str) -> VfsResult<()> {
        self.files.delete(path).await
    }

    async fn rmdir(&self, path: &str) -> VfsResult<()> {
        self.files.rmdir(path).await
    }

    async fn exists(&self, path: &str) -> VfsResult<bool> {
        check_path(path)?;
        self.files.exists(path).await
    }

    async fn stat(&self, path: &str) -> VfsResult<Metadata> {
        check_path(path)?;
        self.files.stat(path).await
    }

    async fn set_times(
        &self,
        path: &str,
        accessed: Option<SystemTime>,
        modified: Option<SystemTime>,
    ) -> VfsResult<()> {
        self.files.set_times(path, accessed, modified).await
    }
}
