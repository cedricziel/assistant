//! The licence notices of what this build embeds.

use anyhow::{Context, Result};

use crate::extract::read_text;
use crate::{embedded_runtime, embedded_shell};

/// The notices of everything the embedded archives hold, or `None` when this
/// build embeds none. Unpacks the archives in memory.
pub fn notices() -> Result<Option<String>> {
    let mut all = String::new();
    for (part, archive) in [
        ("Python runtime", embedded_runtime()),
        ("Shell and its commands", embedded_shell()),
    ] {
        let Some(archive) = archive else {
            continue;
        };
        let notices = read_text(archive, "THIRD-PARTY-NOTICES.md")?.with_context(|| {
            format!("the {part} has no notices; rebuild it with `make sandbox-runtime`")
        })?;
        all.push_str(&format!("# {part}\n\n{notices}\n"));
    }
    Ok((!all.is_empty()).then_some(all))
}
