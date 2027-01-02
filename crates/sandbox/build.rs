// A build script reports failure by panicking.
#![allow(clippy::panic, clippy::expect_used)]

//! Embeds the Python runtime and the shell `make sandbox-runtime` built for the
//! target, whichever there are. `ASSISTANT_REQUIRE_SANDBOX=1` makes a missing
//! one a build error.

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=ASSISTANT_REQUIRE_SANDBOX");
    println!("cargo::rerun-if-changed=artifact");

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("set by cargo");
    let target = env::var("TARGET").expect("set by cargo");
    let artifacts = PathBuf::from(manifest_dir).join("artifact").join(&target);
    let required = env::var("ASSISTANT_REQUIRE_SANDBOX").is_ok_and(|value| value == "1");

    for (name, cfg, variable) in [
        ("runtime", "sandbox_runtime", "SANDBOX_RUNTIME_ARCHIVE"),
        ("shell", "sandbox_shell", "SANDBOX_SHELL_ARCHIVE"),
    ] {
        println!("cargo::rustc-check-cfg=cfg({cfg})");
        let archive = artifacts.join(format!("{name}.tar.zst"));
        if archive.is_file() {
            println!("cargo::rustc-cfg={cfg}");
            println!("cargo::rustc-env={variable}={}", archive.display());
        } else if required {
            panic!(
                "ASSISTANT_REQUIRE_SANDBOX=1, but there is no sandbox {name} at {}. \
                 Run `make sandbox-runtime SANDBOX_TARGET={target}`.",
                archive.display()
            );
        } else {
            println!(
                "cargo::warning=no sandbox {name} for {target}, building without it. \
                 Run `make sandbox-runtime` to embed it."
            );
        }
    }
}
