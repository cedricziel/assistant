//! Extraction of the runtime archive into the install root. The archive here is
//! a stand-in, so these run without the built runtime.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Command;

use assistant_sandbox::{RuntimeFiles, extract_runtime, extract_shell};

const FILES: &[(&str, &str)] = &[
    ("runtime.cwasm", "native code"),
    ("python-stdlib/encodings/__init__.py", "codecs"),
    ("site-packages/tzdata/__init__.py", "zones"),
];

const SHELL_FILES: &[(&str, &str)] = &[
    ("shell.cwasm", "native shell"),
    ("commands/jq.cwasm", "native jq"),
    ("THIRD-PARTY-NOTICES.md", "licences"),
];

fn archive() -> Vec<u8> {
    packed(FILES)
}

fn packed(files: &[(&str, &str)]) -> Vec<u8> {
    let mut tar = tar::Builder::new(zstd::Encoder::new(Vec::new(), 1).unwrap());
    for (path, content) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        tar.append_data(&mut header, path, content.as_bytes())
            .unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn assert_intact(files: &RuntimeFiles) {
    let read = |path: &Path| fs::read_to_string(path).unwrap();
    assert_eq!(read(&files.runtime), "native code");
    assert_eq!(read(&files.stdlib.join("encodings/__init__.py")), "codecs");
    assert_eq!(
        read(&files.site_packages.join("tzdata/__init__.py")),
        "zones"
    );
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn first_use_extracts_into_the_cache_folder_of_the_install_root() {
    let root = tempfile::tempdir().unwrap();

    let files = extract_runtime(&archive(), root.path()).unwrap();

    assert_intact(&files);
    assert!(files.runtime.starts_with(root.path().join("cache/sandbox")));
}

#[test]
fn a_second_use_reuses_the_extracted_files() {
    let root = tempfile::tempdir().unwrap();
    let first = extract_runtime(&archive(), root.path()).unwrap();
    let inode = fs::metadata(&first.runtime).unwrap().ino();

    let second = extract_runtime(&archive(), root.path()).unwrap();

    assert_eq!(second.runtime, first.runtime);
    assert_eq!(fs::metadata(&second.runtime).unwrap().ino(), inode);
}

#[test]
fn a_tampered_tree_is_replaced() {
    type Tamper = fn(&RuntimeFiles);
    let tampering: [(&str, Tamper); 4] = [
        ("changed file", |files| {
            fs::write(&files.runtime, "other code!").unwrap();
        }),
        ("removed file", |files| {
            fs::remove_file(files.stdlib.join("encodings/__init__.py")).unwrap();
        }),
        ("added file", |files| {
            fs::write(files.stdlib.join("sitecustomize.py"), "added").unwrap();
        }),
        ("file swapped for a link with the same content", |files| {
            let copy = files
                .runtime
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("copy");
            fs::rename(&files.runtime, &copy).unwrap();
            std::os::unix::fs::symlink(&copy, &files.runtime).unwrap();
        }),
    ];

    for (case, tamper) in tampering {
        let root = tempfile::tempdir().unwrap();
        tamper(&extract_runtime(&archive(), root.path()).unwrap());

        let files = extract_runtime(&archive(), root.path()).unwrap();

        assert_intact(&files);
        assert!(!files.stdlib.join("sitecustomize.py").exists(), "{case}");
        assert!(
            fs::symlink_metadata(&files.runtime).unwrap().is_file(),
            "{case}"
        );
    }
}

#[test]
fn only_the_owner_can_read_or_write_the_files() {
    let root = tempfile::tempdir().unwrap();
    let files = extract_runtime(&archive(), root.path()).unwrap();
    let runtime_dir = files.runtime.parent().unwrap();
    // Loosened behind our back: the next use tightens it again.
    fs::set_permissions(runtime_dir, fs::Permissions::from_mode(0o755)).unwrap();

    extract_runtime(&archive(), root.path()).unwrap();

    for dir in [
        root.path().join("cache/sandbox"),
        runtime_dir.to_path_buf(),
        files.stdlib.clone(),
        files.stdlib.join("encodings"),
    ] {
        assert_eq!(mode(&dir), 0o700, "{}", dir.display());
    }
    assert_eq!(mode(&files.runtime), 0o600);
}

#[test]
fn the_shell_is_extracted_beside_the_runtime_and_checked_the_same_way() {
    let root = tempfile::tempdir().unwrap();
    let runtime = extract_runtime(&archive(), root.path()).unwrap();

    let shell = extract_shell(&packed(SHELL_FILES), root.path()).unwrap();
    fs::write(shell.commands.join("jq.cwasm"), "other code").unwrap();
    let shell = extract_shell(&packed(SHELL_FILES), root.path()).unwrap();

    let read = |path: &Path| fs::read_to_string(path).unwrap();
    assert_eq!(read(&shell.shell), "native shell");
    assert_eq!(read(&shell.commands.join("jq.cwasm")), "native jq");
    assert_eq!(read(&shell.notices), "licences");
    assert!(shell.shell.starts_with(root.path().join("cache/sandbox")));
    assert_eq!(mode(&shell.shell), 0o600);
    assert_eq!(mode(&shell.commands), 0o700);
    assert_intact(&runtime);
}

const CHILD_ROOT: &str = "ASSISTANT_SANDBOX_TEST_EXTRACT_ROOT";

#[test]
fn processes_extracting_at_once_all_get_intact_files() {
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        assert_intact(&extract_runtime(&archive(), Path::new(&root)).unwrap());
        return;
    }
    let root = tempfile::tempdir().unwrap();

    let children: Vec<_> = (0..8)
        .map(|_| {
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "processes_extracting_at_once_all_get_intact_files",
                ])
                .env(CHILD_ROOT, root.path())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();

    for child in children {
        let output = child.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{stdout}");
        assert!(stdout.contains("1 passed"), "{stdout}");
    }
    assert_intact(&extract_runtime(&archive(), root.path()).unwrap());
}
