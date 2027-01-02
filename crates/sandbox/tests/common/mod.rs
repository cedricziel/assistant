//! The sandbox under test, shared by the tests that need the real runtime.

use std::io::Write;
use std::path::Path;
use std::sync::LazyLock;

use assistant_core::{CodeOutcome, CodeRequest, CodeSandbox};
use assistant_sandbox::EryxSandbox;

/// The sandbox shared by the tests of one file.
pub fn sandbox() -> Option<&'static EryxSandbox> {
    // Under the target folder, so the extraction is reused between runs.
    static SANDBOX: LazyLock<Option<EryxSandbox>> =
        LazyLock::new(|| load(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("sandbox-install")));
    SANDBOX.as_ref()
}

/// `None` when this build embeds no runtime. CI sets
/// `ASSISTANT_REQUIRE_SANDBOX=1`, so there the build fails instead.
pub fn load(install_root: &Path) -> Option<EryxSandbox> {
    let sandbox = EryxSandbox::load(install_root).expect("the embedded runtime loads");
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
        .run(CodeRequest::new(code))
        .await
        .expect("the sandbox itself works")
}
