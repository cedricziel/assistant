//! Workspace-root confinement shared by the file tools.

use std::path::PathBuf;

use assistant_core::permission::WorkspaceRoots;
use assistant_core::types::conversation::ExecutionContext;

/// The workspace roots for this call: the persona workspace plus `extra_roots`.
pub(crate) fn roots(ctx: &ExecutionContext, extra_roots: &[String]) -> WorkspaceRoots {
    WorkspaceRoots::for_agent(&ctx.agent_id, extra_roots)
}

/// Resolve `raw` (symlinks and `..` included) and require it to lie inside the
/// roots. The returned path is the resolved one; use it for the actual I/O.
/// The error is the refusal to show the model.
pub(crate) fn confine(
    ctx: &ExecutionContext,
    extra_roots: &[String],
    raw: &str,
) -> Result<PathBuf, String> {
    roots(ctx, extra_roots)
        .confine(raw)
        .map_err(|outside| format!("{outside}; file tools are confined to the workspace roots"))
}
