//! `assistant sandbox check`: does this build run sandboxed code?

use anyhow::{Context, Result, bail};

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{CodeRequest, CodeSandbox, CodeStatus, ScriptResult};
use assistant_sandbox::EryxSandbox;

/// Reads the bundled time zone data, so a packaging mistake in the standard
/// library shows as well as an engine that does not start.
const SCRIPT: &str = "\
import datetime, zoneinfo
berlin = zoneinfo.ZoneInfo('Europe/Berlin')
result = datetime.datetime(2027, 1, 1, tzinfo=berlin).utcoffset().total_seconds()
";

/// Run one script in this binary's sandbox, unpacked into a scratch folder so
/// that no install is read or written.
pub async fn check() -> Result<()> {
    let scratch = tempfile::tempdir().context("creating a scratch folder")?;
    let root = scratch.path().to_path_buf();
    let sandbox =
        tokio::task::spawn_blocking(move || EryxSandbox::load(&root, &SandboxConfig::default()))
            .await
            .context("loading the runtime panicked")
            .flatten()?
            .context("this build has no sandbox runtime")?;

    let outcome = sandbox.run(CodeRequest::new(SCRIPT), None).await?;
    let expected = ScriptResult::Json(serde_json::json!(3600.0));
    if outcome.status != CodeStatus::Completed || outcome.result != expected {
        bail!("the sandbox gave the wrong answer: {outcome:?}");
    }
    println!("sandbox ok");
    Ok(())
}
