//! Builtin handler for the `memory` tool: read, search and append to the
//! persistent memory files, several operations per call.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use assistant_core::permission::WorkspaceRoots;
use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{
    LlmProvider, ToolHandler, ToolOutput, base_dir, resolve, types::agent::OrgConfig,
};
use assistant_storage::StorageLayer;

use super::memory_search::MemorySearch;
use super::operations::{self, Report};

const TARGETS: &str = "soul, identity, user, tools, memory, or notes/YYYY-MM-DD";

pub struct MemoryHandler {
    config: Arc<OrgConfig>,
    search: MemorySearch,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Operation {
    Read { target: String },
    Search { query: String, limit: Option<i64> },
    Append { target: String, text: String },
}

impl MemoryHandler {
    pub fn new(
        config: Arc<OrgConfig>,
        storage: Arc<StorageLayer>,
        llm: Arc<dyn LlmProvider>,
    ) -> Self {
        Self {
            config,
            search: MemorySearch::new(storage, llm),
        }
    }

    /// Map a target name to an absolute path within the agent memory root.
    fn resolve_target(&self, target: &str) -> Result<PathBuf, String> {
        self.target_path(target)
            .ok_or_else(|| format!("Unknown target '{target}'. Use: {TARGETS}"))
    }

    fn target_path(&self, target: &str) -> Option<PathBuf> {
        let mem = &self.config.memory;
        let base = base_dir();
        let root = base.as_deref();

        let path = match target {
            "soul" => resolve(&mem.soul_path, root, "SOUL.md")?,
            "identity" => resolve(&mem.identity_path, root, "IDENTITY.md")?,
            "user" => resolve(&mem.user_path, root, "USER.md")?,
            "tools" => resolve(&mem.tools_path, root, "TOOLS.md")?,
            "memory" => resolve(&mem.memory_path, root, "MEMORY.md")?,
            notes => {
                let date = notes.strip_prefix("notes/").filter(|d| is_iso_date(d))?;
                resolve(&mem.notes_dir, root, "memory")?.join(format!("{date}.md"))
            }
        };

        // Security: verify the resolved path stays within the runtime memory root.
        if let Some(base) = &base
            && !inside(&path, base)
        {
            return None;
        }
        Some(path)
    }

    /// Run one operation. The error is for the model.
    async fn apply(&self, operation: &Operation) -> Result<String, String> {
        match operation {
            Operation::Read { target } => read(target, &self.resolve_target(target)?).await,
            Operation::Search { query, limit } => self.search.run(query, *limit).await,
            Operation::Append { target, text } => {
                let path = self.resolve_target(target)?;
                append(&path, text)
                    .await
                    .map_err(|e| format!("Failed to write '{}': {e}", path.display()))?;
                Ok(format!("Appended to {}", path.display()))
            }
        }
    }
}

async fn read(target: &str, path: &Path) -> Result<String, String> {
    match tokio::fs::read_to_string(path).await {
        Ok(text) => Ok(format!("File: {}\n\n{}", path.display(), text.trim_end())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(format!("{target} does not exist yet ({})", path.display()))
        }
        Err(e) => Err(format!("Failed to read '{}': {e}", path.display())),
    }
}

/// Add `text` on its own line, creating the file if needed.
async fn append(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await?;
    file.write_all(format!("\n{text}").as_bytes()).await?;
    file.flush().await
}

#[async_trait]
impl ToolHandler for MemoryHandler {
    fn name(&self) -> &str {
        "memory"
    }

    fn description(&self) -> &str {
        "Read, search and append to your persistent memory. Put everything you need in one call; \
         operations run in order, and \
         each succeeds or fails on its own. read: return a memory file. search: find past notes and \
         conversations by meaning or keyword. append: add text on a new line, for example a \
         daily note entry. To change existing text, use file-edit."
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "operations": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": operations::MAX_OPERATIONS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "action": {"type": "string", "enum": ["read", "search", "append"]},
                            "target": {"type": "string", "description": format!("read, append: {TARGETS}")},
                            "text": {"type": "string", "description": "append: text to add"},
                            "query": {"type": "string", "description": "search: what to look for"},
                            "limit": {"type": "integer", "minimum": 1, "maximum": 20, "description": "search: max results (default: 5)"}
                        },
                        "required": ["action"]
                    }
                }
            },
            "required": ["operations"]
        })
    }

    fn is_mutating(&self) -> bool {
        true
    }

    async fn run(
        &self,
        params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let operations: Vec<Operation> = match operations::parse(params) {
            Ok(operations) => operations,
            Err(message) => return Ok(ToolOutput::error(message)),
        };
        let mut report = Report::new(operations.len());
        for operation in &operations {
            report.push(self.apply(operation).await);
        }
        Ok(report.into_output())
    }
}

/// Whether `path`, with symlinks resolved, lies in `dir`.
fn inside(path: &Path, dir: &Path) -> bool {
    WorkspaceRoots::new([dir.to_string_lossy()])
        .confine(&path.to_string_lossy())
        .is_ok()
}

/// `YYYY-MM-DD`: positions 4 and 7 are `-`, the rest digits.
fn is_iso_date(date: &str) -> bool {
    date.len() == 10
        && date.chars().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
}

#[cfg(test)]
mod tests {
    use assistant_llm_provider::scripted::ScriptedLlmProvider;

    use super::*;

    #[test]
    fn date_validation_rejects_all_dashes() {
        assert!(
            !is_iso_date("----------"),
            "all-dash string should be rejected"
        );
    }

    #[test]
    fn date_validation_rejects_bad_structure() {
        assert!(!is_iso_date("99-99-9999"), "digits in wrong positions");
        assert!(!is_iso_date("2026-1-1"), "short date should be rejected");
    }

    #[test]
    fn date_validation_accepts_valid_date() {
        assert!(
            is_iso_date("2026-02-26"),
            "valid ISO date should be accepted"
        );
    }

    /// A handler whose memory files live in the returned directory.
    async fn handler() -> (tempfile::TempDir, MemoryHandler) {
        let root = tempfile::tempdir().unwrap();
        let mut config = OrgConfig::default();
        assistant_core::apply_agent_context(&mut config, root.path(), "default");
        let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
        let llm = Arc::new(ScriptedLlmProvider::new());
        let handler = MemoryHandler::new(Arc::new(config), storage, llm);
        (root, handler)
    }

    async fn call(handler: &MemoryHandler, operations: Value) -> ToolOutput {
        let ctx = ExecutionContext {
            conversation_id: uuid::Uuid::nil(),
            agent_id: "default".to_string(),
            turn: 0,
            interface: assistant_core::types::conversation::Interface::Cli,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        };
        let params = HashMap::from([("operations".to_string(), operations)]);
        handler.run(params, &ctx).await.unwrap()
    }

    #[tokio::test]
    async fn configured_paths_resolve_without_a_runtime_agent_root() {
        let (root, handler) = handler().await;
        assert_eq!(
            handler.resolve_target("user"),
            Ok(root.path().join("agents/default/USER.md"))
        );
    }

    #[tokio::test]
    async fn operations_run_in_order_in_one_call() {
        let (_root, handler) = handler().await;
        let out = call(
            &handler,
            json!([
                {"action": "append", "target": "user", "text": "likes indigo"},
                {"action": "append", "target": "notes/2026-02-26", "text": "met Ana"},
                {"action": "read", "target": "user"},
                {"action": "read", "target": "notes/2026-02-26"},
                {"action": "search", "query": "indigo"},
            ]),
        )
        .await;
        assert!(out.success, "{}", out.content);
        assert!(out.content.contains("operations[2]"), "{}", out.content);
        assert!(out.content.contains("likes indigo"), "{}", out.content);
        assert!(out.content.contains("met Ana"), "{}", out.content);
        assert!(out.content.contains("index is empty"), "{}", out.content);
    }

    #[tokio::test]
    async fn appended_entries_start_on_their_own_line() {
        let (root, handler) = handler().await;
        for text in ["one", "two"] {
            let op = json!([{"action": "append", "target": "memory", "text": text}]);
            assert!(call(&handler, op).await.success);
        }
        let path = root.path().join("agents/default/MEMORY.md");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "\none\ntwo");
    }

    #[tokio::test]
    async fn unknown_targets_are_rejected() {
        let (_root, handler) = handler().await;
        for target in ["bogus", "", "notes/", "notes/not-a-date", "notes/../user"] {
            let out = call(&handler, json!([{"action": "read", "target": target}])).await;
            assert!(!out.success, "{target:?}");
            assert!(out.content.contains("Unknown target"), "{}", out.content);
        }
    }

    #[tokio::test]
    async fn a_file_that_does_not_exist_yet_is_not_an_error() {
        let (_root, handler) = handler().await;
        let op = json!([{"action": "read", "target": "notes/2026-02-25"}]);
        let out = call(&handler, op).await;
        assert!(out.success, "{}", out.content);
        assert!(
            out.content.contains("does not exist yet"),
            "{}",
            out.content
        );
    }

    #[tokio::test]
    async fn a_failed_operation_does_not_stop_the_others() {
        let (root, handler) = handler().await;
        std::fs::create_dir_all(root.path().join("agents/default/USER.md")).unwrap();
        let out = call(
            &handler,
            json!([
                {"action": "append", "target": "user", "text": "x"},
                {"action": "append", "target": "tools", "text": "x"},
            ]),
        )
        .await;
        assert!(!out.success);
        assert!(
            out.content.contains("operations[0] failed"),
            "{}",
            out.content
        );
        assert!(root.path().join("agents/default/TOOLS.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_memory_root_is_outside_even_if_it_dangles() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let link = root.path().join("USER.md");
        std::os::unix::fs::symlink(outside.path().join("new.md"), &link).unwrap();
        assert!(!inside(&link, root.path()));
        assert!(inside(
            &root.path().join("memory/2026-02-26.md"),
            root.path()
        ));
    }
}
