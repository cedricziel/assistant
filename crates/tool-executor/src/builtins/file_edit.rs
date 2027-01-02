//! Builtin handler for file-edit tool — surgically replaces text in a file.

use std::collections::HashMap;
use std::fs;

use anyhow::Result;
use assistant_core::tool_render::{DiffOperation, ToolRenderData};
use assistant_core::{ToolHandler, ToolOutput, types::conversation::ExecutionContext};
use async_trait::async_trait;
use serde::Deserialize;
use tracing::debug;

use super::render_diff::code_diff;

/// Edits may not grow a file past this size.
const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;

#[derive(Default)]
pub struct FileEditHandler {
    extra_roots: Vec<String>,
}

impl FileEditHandler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Allow access to these directories in addition to the persona workspace.
    pub fn with_extra_roots(mut self, roots: Vec<String>) -> Self {
        self.extra_roots = roots;
        self
    }
}

#[async_trait]
impl ToolHandler for FileEditHandler {
    fn name(&self) -> &str {
        "file-edit"
    }

    fn callable_from_code(&self) -> bool {
        true
    }

    fn description(&self) -> &str {
        "Edit a file by exact text replacement. Put every change to the file in one call: edits \
         apply in order, each to the result of the one before, and nothing is written if any edit \
         fails. old_string must match exactly once unless replace_all is true; include \
         surrounding lines to make it unique."
    }

    fn params_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Absolute or ~-relative path to edit"},
                "edits": {
                    "type": "array",
                    "minItems": 1,
                    "items": {
                        "type": "object",
                        "properties": {
                            "old_string": {"type": "string", "description": "Exact text to find"},
                            "new_string": {"type": "string", "description": "Replacement text; empty deletes the match"},
                            "replace_all": {"type": "boolean", "description": "Replace every match (default: false)"}
                        },
                        "required": ["old_string", "new_string"]
                    }
                }
            },
            "required": ["path", "edits"]
        })
    }

    fn is_mutating(&self) -> bool {
        true
    }

    fn output_schema(&self) -> Option<serde_json::Value> {
        ToolRenderData::schema("code_diff")
    }

    async fn run(
        &self,
        params: HashMap<String, serde_json::Value>,
        ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let path_str = match params.get("path").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => return Ok(ToolOutput::error("Missing required parameter 'path'")),
        };

        let edits = match parse_edits(&params) {
            Ok(edits) => edits,
            Err(message) => return Ok(ToolOutput::error(message)),
        };

        let path = match super::confine::confine(ctx, &self.extra_roots, &path_str) {
            Ok(p) => p,
            Err(refusal) => return Ok(ToolOutput::error(refusal)),
        };
        debug!(path = %path.display(), "file-edit access");

        let content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                return Ok(ToolOutput::error(format!(
                    "Failed to read '{}': {}",
                    path.display(),
                    e
                )));
            }
        };

        let patched = match apply_edits(&content, &edits) {
            Ok(patched) => patched,
            Err(message) => {
                return Ok(ToolOutput::error(format!(
                    "'{}' was not changed: {message}",
                    path.display()
                )));
            }
        };

        match fs::write(&path, patched.as_bytes()) {
            Ok(()) => Ok(ToolOutput::success(format!("Edited '{}'", path.display()))
                .with_render(code_diff(&path, DiffOperation::Edit, &content, &patched))),
            Err(e) => Ok(ToolOutput::error(format!(
                "Failed to write '{}': {}",
                path.display(),
                e
            ))),
        }
    }
}

#[derive(Deserialize)]
struct Edit {
    old_string: String,
    new_string: String,
    #[serde(default)]
    replace_all: bool,
}

fn parse_edits(params: &HashMap<String, serde_json::Value>) -> Result<Vec<Edit>, String> {
    let edits = params
        .get("edits")
        .ok_or("Missing required parameter 'edits'")?;
    let edits: Vec<Edit> =
        serde_json::from_value(edits.clone()).map_err(|e| format!("Invalid 'edits': {e}"))?;
    if edits.is_empty() {
        return Err("'edits' must contain at least one edit".to_string());
    }
    if let Some(i) = edits.iter().position(|e| e.old_string.is_empty()) {
        return Err(format!("edits[{i}]: 'old_string' must not be empty"));
    }
    Ok(edits)
}

fn apply_edits(content: &str, edits: &[Edit]) -> Result<String, String> {
    let mut text = content.to_string();
    for (i, edit) in edits.iter().enumerate() {
        let old = edit.old_string.as_str();
        let first = text.find(old);
        if first.is_none() {
            return Err(format!("edits[{i}]: 'old_string' not found"));
        }
        // Comparing positions also catches matches that overlap.
        if first != text.rfind(old) && !edit.replace_all {
            return Err(format!(
                "edits[{i}]: 'old_string' matches more than once; add surrounding text to make \
                 it unique, or set replace_all"
            ));
        }
        let growth = edit.new_string.len().saturating_sub(old.len());
        let size = growth
            .saturating_mul(text.matches(old).count())
            .saturating_add(text.len());
        if growth > 0 && size > MAX_FILE_BYTES {
            return Err(format!(
                "edits[{i}]: the file would grow past {} MB",
                MAX_FILE_BYTES / (1024 * 1024)
            ));
        }
        text = text.replace(old, &edit.new_string);
    }
    Ok(text)
}
