//! Both halves of the engine, the library and the embedded runtime, come from a
//! Wasmtime without the known advisories.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

use assistant_sandbox::{embedded_runtime, embedded_shell};

/// The first release of each that fixes every advisory known in Wasmtime 51.0.
const WASMTIME: [u64; 3] = [51, 0, 2];
const CRANELIFT: [u64; 3] = [0, 138, 2];

/// The versions a lock file holds of the Wasmtime and Cranelift crates.
fn locked(lock: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(lock);
    let lock: toml::Table = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .parse()
        .unwrap();
    let versions = |family: &str| {
        lock["package"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|package| {
                let name = package["name"].as_str().unwrap();
                // Not `wasmtimer`, which is someone else's.
                name == family || name.starts_with(&format!("{family}-"))
            })
            .map(|package| package["version"].as_str().unwrap().to_owned())
            .collect::<BTreeSet<_>>()
    };
    (versions("wasmtime"), versions("cranelift"))
}

fn parse(version: &str) -> [u64; 3] {
    let parts: Vec<u64> = version
        .split('.')
        .map(|part| part.parse().unwrap())
        .collect();
    parts.try_into().unwrap()
}

/// The text of `wasmtime-version` in a sandbox archive, and of `code`.
fn stamp_and_code(archive: &[u8], code: &str) -> (String, Vec<u8>) {
    let (mut stamp, mut bytes) = (String::new(), Vec::new());
    let mut archive = tar::Archive::new(zstd::Decoder::new(archive).unwrap());
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        match entry.path().unwrap().to_str() {
            Some("wasmtime-version") => {
                entry.read_to_string(&mut stamp).unwrap();
            }
            Some(name) if name == code => {
                entry.read_to_end(&mut bytes).unwrap();
            }
            _ => {}
        }
    }
    (stamp.trim().to_owned(), bytes)
}

fn assert_at_least(versions: &BTreeSet<String>, least: [u64; 3], what: &str) {
    assert!(!versions.is_empty(), "no {what} is locked");
    for version in versions {
        assert!(parse(version) >= least, "{what} {version} is locked");
    }
}

#[test]
fn the_library_and_the_precompiler_lock_a_fixed_wasmtime() {
    let library = locked("Cargo.lock");
    let precompiler = locked("third_party/eryx-precompile/Cargo.lock");

    for (wasmtime, cranelift) in [&library, &precompiler] {
        assert_at_least(wasmtime, WASMTIME, "Wasmtime");
        assert_at_least(cranelift, CRANELIFT, "Cranelift");
    }
    assert_eq!(library, precompiler, "the precompiler matches the library");
}

/// Wasmtime's version check compares only major versions, so it does not say
/// that a runtime is stale.
#[test]
fn the_embedded_runtime_was_compiled_by_the_locked_wasmtime() {
    let Some(archive) = embedded_runtime() else {
        return;
    };
    let (stamp, runtime) = stamp_and_code(archive, "runtime.cwasm");

    // What the runtime says itself: Wasmtime 51.0.1 added the `enable_licm`
    // compiler setting and turns it off when fuel is counted. It is recorded as
    // a length-prefixed name followed by `Bool(false)`.
    let licm_off = b"\x0benable_licm\x02\x00";
    assert!(
        runtime
            .windows(licm_off.len())
            .any(|window| window == licm_off),
        "runtime.cwasm was compiled by a Wasmtime without the fuel fix; \
         rebuild it with `make sandbox-runtime`"
    );
    // The exact release, which only the build script can tell.
    let (wasmtime, _) = locked("Cargo.lock");
    assert_eq!(
        BTreeSet::from([stamp]),
        wasmtime,
        "rebuild the runtime with `make sandbox-runtime`"
    );
}

#[test]
fn the_embedded_shell_was_compiled_by_the_locked_wasmtime() {
    let Some(archive) = embedded_shell() else {
        return;
    };

    let (stamp, shell) = stamp_and_code(archive, "shell.cwasm");

    assert!(!shell.is_empty(), "the archive holds no shell.cwasm");
    let (wasmtime, _) = locked("Cargo.lock");
    assert_eq!(
        BTreeSet::from([stamp]),
        wasmtime,
        "rebuild the shell with `make sandbox-runtime`"
    );
}
