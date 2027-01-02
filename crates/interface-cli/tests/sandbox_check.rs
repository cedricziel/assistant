//! `assistant sandbox` against the built binary, on a build with or
//! without the sandbox runtime.

use std::process::{Command, Output};

use tempfile::TempDir;

fn assistant(home: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_assistant"))
        .args(args)
        .env("HOME", home.path())
        .env_remove("XDG_CACHE_HOME")
        .env_remove("ASSISTANT_PERSONA")
        .output()
        .expect("the binary runs")
}

#[test]
fn the_check_passes_exactly_when_the_build_has_a_runtime() {
    let home = tempfile::tempdir().unwrap();

    let output = assistant(&home, &["sandbox", "check"]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if assistant_sandbox::embedded_runtime().is_some() {
        assert!(output.status.success(), "{stderr}");
        assert!(stdout.contains("sandbox ok"), "{stdout}");
    } else {
        assert!(!output.status.success(), "{stdout}");
        assert!(stderr.contains("no sandbox runtime"), "{stderr}");
    }
    let written = std::fs::read_dir(home.path()).unwrap().count();
    assert_eq!(written, 0, "the check leaves HOME untouched");
}

#[test]
fn the_notices_of_the_embedded_parts_are_printed() {
    let home = tempfile::tempdir().unwrap();

    let output = assistant(&home, &["sandbox", "notices"]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if assistant_sandbox::embedded_runtime().is_some() {
        assert!(output.status.success(), "{stderr}");
        assert!(stdout.contains("## CPython"), "no CPython licence");
    } else {
        assert!(!output.status.success(), "{stdout}");
        assert!(stderr.contains("embeds no sandbox"), "{stderr}");
    }
    let written = std::fs::read_dir(home.path()).unwrap().count();
    assert_eq!(written, 0, "printing them leaves HOME untouched");
}

#[test]
fn the_check_is_hidden_from_help() {
    let home = tempfile::tempdir().unwrap();

    let output = assistant(&home, &["--help"]);

    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("doctor"), "{help}");
    assert!(!help.contains("sandbox"), "{help}");
}
