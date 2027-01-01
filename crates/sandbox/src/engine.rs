//! [`CodeSandbox`] on the eryx engine.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result};
use assistant_core::{CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult};
use async_trait::async_trait;
use eryx::{ErrorKind, PrecompiledArtifact, ResourceLimits, Sandbox};

use crate::{embedded_runtime, extract_runtime};

/// Runs Python in a WebAssembly guest with no network, no environment and no
/// host files beyond the read-only runtime.
pub struct EryxSandbox {
    /// Every run starts its own interpreter from this.
    sandbox: Sandbox,
}

impl EryxSandbox {
    /// Extract the runtime this build embeds into `install_root` and load it.
    /// `Ok(None)` when the build embeds no runtime. Blocks.
    pub fn load(install_root: &Path) -> Result<Option<Self>> {
        embedded_runtime()
            .map(|archive| load_runtime(archive, install_root))
            .transpose()
    }
}

/// The only place native code is loaded from disk.
fn load_runtime(archive: &[u8], install_root: &Path) -> Result<EryxSandbox> {
    let files = extract_runtime(archive, install_root)?;
    let runtime = File::open(&files.runtime).context("opening the sandbox runtime")?;
    let length = runtime.metadata()?.len();
    // SAFETY: `extract_runtime` has just compared the file with the runtime
    // built into this binary, in a folder only this user can write.
    let artifact = unsafe { PrecompiledArtifact::from_file(runtime, length) }
        .context("loading the sandbox runtime; rebuild it with `make sandbox-runtime`")?;
    // SAFETY: as above.
    let builder = unsafe { Sandbox::builder().with_precompiled_artifact(artifact) };
    let sandbox = builder
        .with_python_stdlib(files.stdlib)
        .with_site_packages(files.site_packages)
        // The engine's clocks also count time spent waiting on the host, so
        // time is not left to them.
        .with_resource_limits(
            ResourceLimits::default()
                .with_execution_timeout(None)
                .with_callback_timeout(None),
        )
        .build()
        .context("starting the sandbox")?;
    Ok(EryxSandbox { sandbox })
}

#[async_trait]
impl CodeSandbox for EryxSandbox {
    async fn run(&self, request: CodeRequest) -> Result<CodeOutcome> {
        match self.sandbox.execute(&request.code).await {
            Ok(done) => Ok(CodeOutcome {
                status: CodeStatus::Completed,
                stdout: done.stdout_text(),
                stderr: done.stderr_text(),
                result: script_result(done.result, done.result_error),
            }),
            Err(error) => match error.into_kind() {
                ErrorKind::ScriptFailed {
                    message, stdout, ..
                } => {
                    let (stderr, traceback) = split_traceback(message);
                    Ok(CodeOutcome {
                        status: CodeStatus::Failed { traceback },
                        stdout: String::from_utf8_lossy(&stdout).into_owned(),
                        stderr,
                        result: ScriptResult::Unset,
                    })
                }
                failure => Err(failure).context("the sandbox failed"),
            },
        }
    }
}

/// The engine reports a failure as everything the script wrote to stderr with
/// the traceback at its end. Returns the two separately.
fn split_traceback(mut message: String) -> (String, String) {
    let start = message
        .find("Traceback (most recent call last):")
        .unwrap_or(0);
    let traceback = message.split_off(start);
    (message, traceback)
}

/// The guest serialises `result` itself and says why when it cannot.
fn script_result(json: Option<String>, error: Option<String>) -> ScriptResult {
    match (json, error) {
        (_, Some(error)) => ScriptResult::NotJson(error),
        // Python writes `NaN` and `Infinity`, which are not JSON.
        (Some(json), None) => match serde_json::from_str(&json) {
            Ok(value) => ScriptResult::Json(value),
            Err(error) => ScriptResult::NotJson(error.to_string()),
        },
        (None, None) => ScriptResult::Unset,
    }
}
