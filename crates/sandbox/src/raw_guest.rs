//! What the host permits a guest that is not Python.
//!
//! Python's own modules refuse much of this before the host is asked. A script
//! that takes over its interpreter goes past them, so these tests run a small
//! hand-written guest that calls the host directly, in the sandbox the server
//! uses.

use std::fs;
use std::path::Path;

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{CodeRequest, CodeSandbox, CodeStatus};
use wit_component::{ComponentEncoder, StringEncoding, embed_component_metadata};
use wit_parser::Resolve;

use crate::RuntimeFiles;
use crate::engine::EryxSandbox;

fn guest() -> Vec<u8> {
    let mut module = wat::parse_str(include_str!("raw_guest/guest.wat")).unwrap();
    let mut resolve = Resolve::default();
    let package = resolve
        .push_str("guest.wit", include_str!("raw_guest/guest.wit"))
        .unwrap();
    let world = resolve.select_world(&[package], Some("guest")).unwrap();
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8, false).unwrap();
    let mut encoder = ComponentEncoder::default();
    encoder.module(&module).unwrap();
    encoder.encode().unwrap()
}

/// Everything the guest printed.
async fn attempts(root: &Path) -> String {
    let files = RuntimeFiles {
        runtime: root.join("unused"),
        stdlib: root.join("stdlib"),
        site_packages: root.join("site-packages"),
        empty: root.join("empty"),
    };
    for folder in [&files.stdlib, &files.site_packages, &files.empty] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(files.stdlib.join("os.py"), "").unwrap();
    let sandbox = EryxSandbox::start(
        |builder| Ok(builder.with_wasm_bytes(guest())),
        &files,
        &SandboxConfig::default(),
    )
    .unwrap();

    let outcome = sandbox.run(CodeRequest::new(""), None).await.unwrap();

    assert_eq!(outcome.status, CodeStatus::Completed, "{outcome:?}");
    assert!(fs::read_dir(&files.empty).unwrap().next().is_none());
    outcome.stdout
}

#[tokio::test]
async fn the_host_refuses_every_way_to_the_network() {
    let root = tempfile::tempdir().unwrap();

    let printed = attempts(root.path()).await;

    let network: Vec<_> = printed
        .lines()
        .take_while(|line| !line.starts_with("dir"))
        .collect();
    assert_eq!(
        network,
        [
            "tcp 0.2 refused 01",    // access-denied
            "udp 0.2 refused 01",    // access-denied
            "lookup 0.2 refused 20", // permanent-resolver-failure
            "tcp 0.3 refused 00",    // access-denied
            "udp 0.3 refused 00",    // access-denied
            "lookup 0.3 refused 04", // permanent-resolver-failure
            "eryx tcp refused 05",   // not-permitted
        ]
    );
}

#[tokio::test]
async fn the_host_serves_no_files_of_its_own() {
    let root = tempfile::tempdir().unwrap();

    let printed = attempts(root.path()).await;

    let folders: Vec<_> = printed.split("dir ").skip(1).collect();
    // The last two cover the folders of the host, which are empty.
    let mounted = [
        "/data",
        "/tmp",
        "/python-stdlib",
        "/site-packages",
        "/python-stdlib",
        "/site-packages",
    ];
    assert_eq!(folders.len(), 2 * mounted.len(), "{printed}");
    for (folder, (version, name)) in folders
        .iter()
        .zip(["0.2", "0.3"].iter().flat_map(|v| mounted.map(|m| (v, m))))
    {
        assert!(
            folder.starts_with(&format!("{version} {name}\n")),
            "{folder}"
        );
        assert!(folder.contains("climb refused"), "{folder}");
        assert!(folder.contains("absolute refused"), "{folder}");
        let scratch = ["/data", "/tmp"].contains(&name);
        assert_eq!(folder.contains("create allowed"), scratch, "{folder}");
    }
    // The library in memory has the file. The host's folder does not.
    assert_eq!(printed.matches("read allowed").count(), 2, "{printed}");
}
