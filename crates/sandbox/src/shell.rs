//! The shell guest and the commands built for it.

use std::path::Path;

use anyhow::{Context, Result};
use eryx::{Command, Sandbox};

use crate::extract_shell;

/// Each command file of the shell archive, and the names it answers to.
pub const SHELL_COMMANDS: &[(&str, &[&str])] = &[
    (
        "coreutils",
        &[
            "b2sum",
            "base64",
            "basename",
            "cat",
            "comm",
            "cp",
            "cut",
            "date",
            "dirname",
            "head",
            "ls",
            "md5sum",
            "mkdir",
            "mv",
            "paste",
            "printenv",
            "readlink",
            "realpath",
            "rm",
            "rmdir",
            "seq",
            "sha1sum",
            "sha256sum",
            "sha512sum",
            "sleep",
            "sort",
            "tail",
            "tee",
            "touch",
            "tr",
            "uniq",
            "wc",
        ],
    ),
    ("awk", &["awk"]),
    ("sed", &["sed"]),
    ("find", &["find"]),
    ("diffutils", &["cmp", "diff"]),
    ("jq", &["jq"]),
];

/// Extract the shell of `archive` into `install_root` and load it with its
/// commands.
pub(crate) fn load(archive: &[u8], install_root: &Path) -> Result<Sandbox> {
    let files = extract_shell(archive, install_root)?;
    // SAFETY: `extract_shell` has just compared the files with the archive
    // built into this binary, in a folder only this user can write.
    let builder = unsafe { Sandbox::builder().with_precompiled_file(files.shell) };
    let mut builder = builder.shell();
    for (file, names) in SHELL_COMMANDS {
        let path = files.commands.join(format!("{file}.cwasm"));
        // SAFETY: as above.
        let mut command = unsafe { Command::from_precompiled_file(path) }.with_context(|| {
            format!("loading the sandbox command {file}; rebuild it with `make sandbox-runtime`")
        })?;
        // `find -exec` starts other commands.
        if *file == "find" {
            command = command.allow_spawn();
        }
        builder = builder.with_commands(names.iter().copied(), command);
    }
    builder
        .build()
        .context("starting the sandbox shell; rebuild it with `make sandbox-runtime`")
}
