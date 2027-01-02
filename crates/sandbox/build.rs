// A build script reports failure by panicking.
#![allow(clippy::panic, clippy::expect_used)]

//! Embeds the runtime `make sandbox-runtime` built for the target, if there is
//! one. `ASSISTANT_REQUIRE_SANDBOX=1` makes a missing runtime a build error.

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(sandbox_runtime)");
    println!("cargo::rerun-if-env-changed=ASSISTANT_REQUIRE_SANDBOX");
    println!("cargo::rerun-if-changed=artifact");

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("set by cargo");
    let target = env::var("TARGET").expect("set by cargo");
    let archive = PathBuf::from(manifest_dir)
        .join("artifact")
        .join(&target)
        .join("runtime.tar.zst");

    if archive.is_file() {
        println!("cargo::rustc-cfg=sandbox_runtime");
        println!(
            "cargo::rustc-env=SANDBOX_RUNTIME_ARCHIVE={}",
            archive.display()
        );
    } else if env::var("ASSISTANT_REQUIRE_SANDBOX").is_ok_and(|value| value == "1") {
        panic!(
            "ASSISTANT_REQUIRE_SANDBOX=1, but there is no sandbox runtime at {}. \
             Run `make sandbox-runtime SANDBOX_TARGET={target}`.",
            archive.display()
        );
    } else {
        println!(
            "cargo::warning=no sandbox runtime for {target}, building without one. \
             Run `make sandbox-runtime` to embed it."
        );
    }
}
