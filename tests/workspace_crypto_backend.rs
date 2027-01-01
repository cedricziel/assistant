//! Asserts the workspace compiles a single TLS/crypto backend: aws-lc-rs.
//!
//! Having both backends in the tree makes rustls unable to pick a default
//! provider. Configure an offending dependency with its `aws-lc-rs` (or
//! `*-no-provider`) feature instead. `deny.toml` bans ring too; this test fails
//! earlier and without cargo-deny.
//!
//! Cargo.lock lists ring even when nothing enables it, because rustls declares
//! it as an optional dependency. The test therefore reads the resolved graph.

use std::process::Command;

#[test]
fn dependency_graph_builds_aws_lc_rs_and_not_ring() {
    let output = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--workspace", "--all-features", "--locked"])
        .args(["--edges", "normal,build,dev", "--target", "all"])
        .args(["--prefix", "none", "--format", "{p}"])
        .output()
        .expect("run cargo tree");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("cargo tree prints UTF-8");
    let has = |name: &str| {
        stdout
            .lines()
            .any(|line| line.split_whitespace().next() == Some(name))
    };
    assert!(has("aws-lc-rs"), "aws-lc-rs should be the crypto backend");
    assert!(!has("ring"), "ring must not be built; use aws-lc-rs");
}
