//! The sandbox under test, shared by the tests that need the real runtime.

// Each test binary compiles this module and uses only part of it.
#![allow(dead_code)]

use std::io::Write;
use std::path::Path;
use std::sync::LazyLock;

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{CodeOutcome, CodeRequest, CodeSandbox};
use assistant_sandbox::EryxSandbox;

/// Each test file uses its own part of the fake.
#[allow(dead_code)]
pub mod tools;

/// A sandbox shared by the tests that do not care about its caps.
pub fn sandbox() -> Option<&'static EryxSandbox> {
    static SANDBOX: LazyLock<Option<EryxSandbox>> = LazyLock::new(|| {
        load(&SandboxConfig {
            // More tests run side by side than the default admits.
            max_unfinished_runs: 1024,
            ..SandboxConfig::default()
        })
    });
    SANDBOX.as_ref()
}

/// `None` when this build embeds no runtime. CI sets
/// `ASSISTANT_REQUIRE_SANDBOX=1`, so there the build fails instead.
pub fn load(config: &SandboxConfig) -> Option<EryxSandbox> {
    // Under the target folder, so the extraction is reused between runs.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sandbox-install");
    load_from(&root, config)
}

pub fn load_from(install_root: &Path, config: &SandboxConfig) -> Option<EryxSandbox> {
    let sandbox = EryxSandbox::load(install_root, config).expect("the embedded runtime loads");
    if sandbox.is_none() {
        // Written to the handle, which the test harness does not capture.
        let _ = writeln!(
            std::io::stderr(),
            "SKIPPED: no sandbox runtime. Run `make sandbox-runtime` to run these tests."
        );
    }
    sandbox
}

pub async fn run(sandbox: &EryxSandbox, code: &str) -> CodeOutcome {
    sandbox
        .run(CodeRequest::new(code), None)
        .await
        .expect("the sandbox itself works")
}
