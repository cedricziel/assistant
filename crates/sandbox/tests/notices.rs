//! The licence notices of what the sandbox embeds.

use assistant_sandbox::{embedded_runtime, embedded_shell, notices};

#[test]
fn every_embedded_part_is_named_with_its_licence() {
    let notices = notices().unwrap();

    if embedded_runtime().is_none() && embedded_shell().is_none() {
        assert_eq!(notices, None);
        return;
    }
    let notices = notices.unwrap();
    let mut expected = Vec::new();
    if embedded_runtime().is_some() {
        // CPython and what it links, eryx itself, and the time zone data.
        expected.extend([
            "## CPython",
            "PYTHON SOFTWARE FOUNDATION LICENSE",
            "## SQLite",
            "## wasi-libc",
            "Ben Sully",
            "# tzdata",
        ]);
    }
    if embedded_shell().is_some() {
        expected.extend(["## jq", "Oniguruma", "uutils"]);
    }
    for part in expected {
        assert!(notices.contains(part), "{part} is missing");
    }
}
