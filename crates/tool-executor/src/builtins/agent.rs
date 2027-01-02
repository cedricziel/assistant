//! Builtin handler for the `agent` tool: delegate tasks to isolated
//! sub-agents, look at them, and cancel them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use futures::StreamExt;
use futures::stream;
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::info;
use uuid::Uuid;

use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{AgentReportStatus, AgentSpawn, SubagentRunner, ToolHandler, ToolOutput};
use assistant_storage::{AgentRecord, AgentStore, StorageLayer};

use super::operations::{self, Report};

/// Sub-agents of one call that run at the same time. Nested calls run theirs
/// one by one, so this also limits the whole turn.
const MAX_CONCURRENT: usize = 4;
/// Characters of a result shown when listing sub-agents.
const PREVIEW_CHARS: usize = 120;

pub struct AgentHandler {
    runner: Arc<dyn SubagentRunner>,
    storage: Arc<StorageLayer>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Operation {
    Spawn(Spawn),
    Status { agent_id: Option<String> },
    Terminate { agent_id: String },
}

#[derive(Deserialize)]
struct Spawn {
    task: String,
    agent_id: Option<String>,
    system_prompt: Option<String>,
    #[serde(default)]
    allowed_tools: Vec<String>,
}

impl Spawn {
    /// The persona to run as, if the call names one.
    fn persona(&self) -> Option<&str> {
        self.agent_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
    }
}

/// An `agent_id` that several spawns name. They would share one lifecycle
/// record and one cancellation token.
fn repeated_persona(operations: &[Operation]) -> Option<&str> {
    let mut seen = HashSet::new();
    operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::Spawn(spawn) => spawn.persona(),
            _ => None,
        })
        .find(|id| !seen.insert(*id))
}

/// Tools for a sub-agent: those asked for, or the spawning agent's own. A
/// restricted agent cannot hand out tools it lacks. Empty means all tools.
fn tools_for(requested: Vec<String>, own: Option<&[String]>) -> Result<Vec<String>, String> {
    let Some(own) = own else {
        return Ok(requested);
    };
    if requested.is_empty() {
        return Ok(own.to_vec());
    }
    let missing: Vec<&str> = requested
        .iter()
        .filter(|tool| !own.contains(tool))
        .map(String::as_str)
        .collect();
    if missing.is_empty() {
        Ok(requested)
    } else {
        Err(format!(
            "You cannot give a sub-agent tools you may not use: {}",
            missing.join(", ")
        ))
    }
}

impl AgentHandler {
    pub fn new(runner: Arc<dyn SubagentRunner>, storage: Arc<StorageLayer>) -> Self {
        Self { runner, storage }
    }

    async fn spawn(&self, spawn: Spawn, ctx: &ExecutionContext) -> Result<String, String> {
        let persona = spawn.persona().map(String::from);
        let allowed_tools = tools_for(spawn.allowed_tools, ctx.allowed_tools.as_deref())?;
        let persona_bound = persona.is_some();
        let agent_id = persona.unwrap_or_else(|| format!("subagent-{}", Uuid::new_v4()));
        info!(
            agent_id = %agent_id,
            task = %spawn.task,
            parent_depth = ctx.depth,
            allowed_tools = ?allowed_tools,
            "Spawning sub-agent"
        );
        let request = AgentSpawn {
            agent_id: agent_id.clone(),
            task: spawn.task,
            system_prompt: spawn.system_prompt,
            model: None,
            allowed_tools,
            persona_bound,
            parent_conversation_id: Some(ctx.conversation_id),
            parent_agent_id: Some(ctx.agent_id.clone()),
        };
        let report = self
            .runner
            .run_subagent(request, ctx.depth)
            .await
            .map_err(|e| format!("Sub-agent '{agent_id}' failed: {e}"))?;
        match report.status {
            AgentReportStatus::Completed => Ok(report.content),
            AgentReportStatus::Failed => {
                Err(format!("Sub-agent '{agent_id}' failed: {}", report.content))
            }
            AgentReportStatus::Cancelled => Err(format!(
                "Sub-agent '{agent_id}' was cancelled: {}",
                report.content
            )),
        }
    }

    async fn status(
        &self,
        agent_id: Option<&str>,
        ctx: &ExecutionContext,
    ) -> Result<String, String> {
        let store = self.storage.agent_store();
        let Some(agent_id) = agent_id else {
            let agents = store
                .list_by_parent_conversation(&ctx.conversation_id.to_string())
                .await
                .map_err(|e| e.to_string())?;
            return Ok(describe_all(&agents));
        };
        store
            .get(agent_id)
            .await
            .map_err(|e| e.to_string())?
            .map(|agent| describe(&agent))
            .ok_or_else(|| format!("No agent found with id '{agent_id}'"))
    }

    async fn terminate(&self, agent_id: &str) -> Result<String, String> {
        info!(agent_id, "Requesting sub-agent termination");
        match self.runner.cancel_agent(agent_id).await {
            Ok(true) => Ok(format!(
                "Cancellation signal sent to agent '{agent_id}'. The agent will stop at the next \
                 check point."
            )),
            Ok(false) => Err(format!(
                "No running agent found with id '{agent_id}'. It may have already completed or \
                 does not exist."
            )),
            Err(e) => Err(format!("Failed to cancel agent '{agent_id}': {e}")),
        }
    }
}

fn completed_at(agent: &AgentRecord) -> String {
    agent
        .completed_at
        .map_or_else(|| "n/a".to_string(), |at| at.to_rfc3339())
}

fn describe(agent: &AgentRecord) -> String {
    format!(
        "Agent: {}\n\
         Status: {}\n\
         Task: {}\n\
         Depth: {}\n\
         Parent conversation: {}\n\
         Conversation: {}\n\
         Created: {}\n\
         Completed: {}\n\
         Result: {}",
        agent.id,
        agent.status.as_str(),
        agent.task,
        agent.depth,
        agent.parent_conversation_id,
        agent.conversation_id,
        agent.created_at.to_rfc3339(),
        completed_at(agent),
        agent.result_summary.as_deref().unwrap_or("n/a"),
    )
}

fn describe_all(agents: &[AgentRecord]) -> String {
    if agents.is_empty() {
        return "No sub-agents have been spawned in this conversation.".to_string();
    }
    let mut lines = vec![format!(
        "Found {} sub-agent(s) in this conversation:\n",
        agents.len()
    )];
    for agent in agents {
        let result = agent.result_summary.as_deref().unwrap_or("n/a");
        let preview = match result.char_indices().nth(PREVIEW_CHARS) {
            Some((end, _)) => format!("{}...", &result[..end]),
            None => result.to_string(),
        };
        lines.push(format!(
            "- **{}** ({})\n  Task: {}\n  Depth: {} | Created: {} | Completed: {}\n  Result: {}",
            agent.id,
            agent.status.as_str(),
            agent.task,
            agent.depth,
            agent.created_at.to_rfc3339(),
            completed_at(agent),
            preview,
        ));
    }
    lines.join("\n")
}

#[async_trait]
impl ToolHandler for AgentHandler {
    fn name(&self) -> &str {
        "agent"
    }

    fn description(&self) -> &str {
        "Delegate self-contained tasks to isolated sub-agents. One call takes several operations; \
         each succeeds or fails on its own. spawn: run a task in a clean context and wait for its \
         result. Spawns next to each other run at the same time, so put independent tasks in one \
         call. status: one sub-agent, or all of this conversation's without agent_id. terminate: \
         cancel a running sub-agent."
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
                            "action": {"type": "string", "enum": ["spawn", "status", "terminate"]},
                            "task": {"type": "string", "description": "spawn: what to accomplish. Be specific; the sub-agent sees nothing else of this conversation."},
                            "agent_id": {"type": "string", "description": "spawn: existing persona to run as (e.g. 'marketing'), anonymous if omitted. status, terminate: the sub-agent's id"},
                            "system_prompt": {"type": "string", "description": "spawn: replaces the default system prompt"},
                            "allowed_tools": {"type": "array", "items": {"type": "string"}, "description": "spawn: names of the only tools it may use (default: the same as you)"}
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
        ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let operations: Vec<Operation> = match operations::parse(params) {
            Ok(operations) => operations,
            Err(message) => return Ok(ToolOutput::error(message)),
        };
        if let Some(id) = repeated_persona(&operations) {
            return Ok(ToolOutput::error(format!(
                "Two spawns name agent_id '{id}'. Put them in separate calls."
            )));
        }

        let mut report = Report::new(operations.len());
        let mut operations = operations.into_iter().peekable();
        while let Some(operation) = operations.next() {
            match operation {
                Operation::Spawn(first) => {
                    let mut spawns = vec![first];
                    while let Some(Operation::Spawn(next)) =
                        operations.next_if(|op| matches!(op, Operation::Spawn(_)))
                    {
                        spawns.push(next);
                    }
                    let at_once = if ctx.depth == 0 { MAX_CONCURRENT } else { 1 };
                    let mut results = stream::iter(spawns)
                        .map(|spawn| self.spawn(spawn, ctx))
                        .buffered(at_once);
                    while let Some(result) = results.next().await {
                        report.push(result);
                    }
                }
                Operation::Status { agent_id } => {
                    report.push(self.status(agent_id.as_deref(), ctx).await);
                }
                Operation::Terminate { agent_id } => report.push(self.terminate(&agent_id).await),
            }
        }
        Ok(report.into_output())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use tokio::sync::Barrier;

    use assistant_core::AgentReport;
    use assistant_core::types::conversation::Interface;
    use assistant_storage::AgentStatus;

    use super::*;

    /// Answers "done: <task>"; fails tasks that start with "fail". With a
    /// barrier, a task only finishes once enough others run too.
    #[derive(Default)]
    struct MockRunner {
        spawned: Mutex<Vec<(AgentSpawn, u32)>>,
        cancelled: Mutex<Vec<String>>,
        together: Option<Barrier>,
    }

    #[async_trait]
    impl SubagentRunner for MockRunner {
        async fn run_subagent(&self, spawn: AgentSpawn, parent_depth: u32) -> Result<AgentReport> {
            let task = spawn.task.clone();
            self.spawned.lock().unwrap().push((spawn, parent_depth));
            if let Some(barrier) = &self.together {
                barrier.wait().await;
            }
            anyhow::ensure!(!task.starts_with("fail hard"), "broken");
            Ok(AgentReport {
                status: if task.starts_with("fail") {
                    AgentReportStatus::Failed
                } else {
                    AgentReportStatus::Completed
                },
                content: format!("done: {task}"),
                data: None,
            })
        }

        async fn cancel_agent(&self, agent_id: &str) -> Result<bool> {
            self.cancelled.lock().unwrap().push(agent_id.to_string());
            Ok(agent_id == "running")
        }
    }

    struct Fixture {
        storage: Arc<StorageLayer>,
        runner: Arc<MockRunner>,
        handler: AgentHandler,
        ctx: ExecutionContext,
    }

    impl Fixture {
        async fn new(runner: MockRunner) -> Self {
            let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
            let runner = Arc::new(runner);
            Self {
                handler: AgentHandler::new(runner.clone(), storage.clone()),
                storage,
                runner,
                ctx: ExecutionContext {
                    conversation_id: Uuid::new_v4(),
                    agent_id: "parent".to_string(),
                    turn: 0,
                    interface: Interface::Cli,
                    interactive: false,
                    run_id: None,
                    allowed_tools: None,
                    depth: 0,
                    user_id: None,
                    org_id: None,
                    space_id: None,
                },
            }
        }

        async fn run(&self, operations: Value) -> ToolOutput {
            let params = HashMap::from([("operations".to_string(), operations)]);
            self.handler.run(params, &self.ctx).await.unwrap()
        }

        async fn record(&self, id: &str, conversation: Uuid, result: Option<&str>) {
            let store = self.storage.agent_store();
            store
                .create(id, None, &conversation.to_string(), "child", "a task", 1)
                .await
                .unwrap();
            if result.is_some() {
                store
                    .complete(id, AgentStatus::Completed, result)
                    .await
                    .unwrap();
            }
        }
    }

    #[tokio::test]
    async fn a_single_spawn_returns_the_plain_result() {
        let f = Fixture::new(MockRunner::default()).await;
        let out = f
            .run(json!([{
                "action": "spawn", "task": "t", "agent_id": " marketing ",
                "system_prompt": "Be brief.", "allowed_tools": ["file-read"]
            }]))
            .await;
        assert!(out.success);
        assert_eq!(out.content, "done: t");
        let (spawn, depth) = f.runner.spawned.lock().unwrap().remove(0);
        assert_eq!(depth, 0);
        assert_eq!(spawn.agent_id, "marketing");
        assert!(spawn.persona_bound);
        assert_eq!(spawn.system_prompt.as_deref(), Some("Be brief."));
        assert_eq!(spawn.allowed_tools, ["file-read"]);
        assert_eq!(spawn.parent_conversation_id, Some(f.ctx.conversation_id));
        assert_eq!(spawn.parent_agent_id.as_deref(), Some("parent"));
    }

    #[tokio::test]
    async fn adjacent_spawns_run_together_and_report_in_order() {
        let f = Fixture::new(MockRunner {
            together: Some(Barrier::new(3)),
            ..MockRunner::default()
        })
        .await;
        let spawns = json!([
            {"action": "spawn", "task": "a"},
            {"action": "spawn", "task": "b"},
            {"action": "spawn", "task": "c"}
        ]);
        let out = tokio::time::timeout(Duration::from_secs(10), f.run(spawns))
            .await
            .expect("each spawn waits for the other two");
        assert!(out.success, "{}", out.content);
        let at = |needle: &str| out.content.find(needle).unwrap();
        assert!(at("done: a") < at("done: b") && at("done: b") < at("done: c"));
        let ids: HashSet<String> = f
            .runner
            .spawned
            .lock()
            .unwrap()
            .iter()
            .map(|(spawn, _)| spawn.agent_id.clone())
            .collect();
        assert_eq!(ids.len(), 3, "anonymous sub-agents get their own ids");
        assert!(ids.iter().all(|id| id.starts_with("subagent-")));
    }

    #[tokio::test]
    async fn nested_spawns_run_one_at_a_time() {
        let mut f = Fixture::new(MockRunner {
            together: Some(Barrier::new(2)),
            ..MockRunner::default()
        })
        .await;
        f.ctx.depth = 1;
        let spawns = json!([
            {"action": "spawn", "task": "a"},
            {"action": "spawn", "task": "b"}
        ]);
        let waiting = tokio::time::timeout(Duration::from_millis(200), f.run(spawns)).await;
        assert!(waiting.is_err(), "the second spawn waits for the first");
        let spawned = f.runner.spawned.lock().unwrap();
        assert_eq!(spawned.len(), 1);
        assert_eq!(spawned[0].1, 1, "the parent's depth");
    }

    #[tokio::test]
    async fn a_restricted_agent_cannot_hand_out_tools_it_lacks() {
        let mut f = Fixture::new(MockRunner::default()).await;
        f.ctx.allowed_tools = Some(vec!["agent".into(), "file-read".into()]);
        let out = f
            .run(json!([{"action": "spawn", "task": "t", "allowed_tools": ["file-read", "bash"]}]))
            .await;
        assert!(!out.success);
        assert!(out.content.contains("bash"), "{}", out.content);
        assert!(f.runner.spawned.lock().unwrap().is_empty());

        f.run(json!([
            {"action": "spawn", "task": "t"},
            {"action": "spawn", "task": "t", "allowed_tools": ["file-read"]}
        ]))
        .await;
        let spawned = f.runner.spawned.lock().unwrap();
        assert_eq!(
            spawned[0].0.allowed_tools,
            ["agent", "file-read"],
            "inherited"
        );
        assert_eq!(spawned[1].0.allowed_tools, ["file-read"]);
    }

    #[tokio::test]
    async fn a_failed_spawn_keeps_the_other_results() {
        let f = Fixture::new(MockRunner::default()).await;
        let out = f
            .run(json!([
                {"action": "spawn", "task": "fail"},
                {"action": "spawn", "task": "fail hard"},
                {"action": "spawn", "task": "c"}
            ]))
            .await;
        assert!(!out.success);
        for part in [
            "operations[0] failed",
            "operations[1] failed",
            "broken",
            "done: c",
        ] {
            assert!(out.content.contains(part), "{part}: {}", out.content);
        }
    }

    #[tokio::test]
    async fn one_persona_cannot_be_spawned_twice_in_a_call() {
        let f = Fixture::new(MockRunner::default()).await;
        let out = f
            .run(json!([
                {"action": "spawn", "task": "a", "agent_id": "marketing"},
                {"action": "spawn", "task": "b", "agent_id": "marketing "}
            ]))
            .await;
        assert!(!out.success);
        assert!(out.content.contains("'marketing'"), "{}", out.content);
        assert!(f.runner.spawned.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn status_lists_only_this_conversations_agents() {
        let f = Fixture::new(MockRunner::default()).await;
        let none = f.run(json!([{"action": "status"}])).await;
        assert!(none.content.contains("No sub-agents"), "{}", none.content);

        f.record("mine", f.ctx.conversation_id, None).await;
        f.record("other", Uuid::new_v4(), None).await;
        let out = f.run(json!([{"action": "status"}])).await;
        assert!(
            out.content.contains("**mine** (running)"),
            "{}",
            out.content
        );
        assert!(!out.content.contains("other"), "{}", out.content);
    }

    #[tokio::test]
    async fn status_cuts_long_results_on_a_char_boundary() {
        let f = Fixture::new(MockRunner::default()).await;
        let long = format!("a{}", "é".repeat(200));
        f.record("x", f.ctx.conversation_id, Some(&long)).await;
        let out = f.run(json!([{"action": "status"}])).await;
        let preview = format!("a{}...", "é".repeat(PREVIEW_CHARS - 1));
        assert!(out.content.contains(&preview), "{}", out.content);
    }

    #[tokio::test]
    async fn status_of_one_agent_shows_its_whole_result() {
        let f = Fixture::new(MockRunner::default()).await;
        let long = "é".repeat(200);
        f.record("x", f.ctx.conversation_id, Some(&long)).await;
        let out = f.run(json!([{"action": "status", "agent_id": "x"}])).await;
        assert!(out.content.contains(&long) && out.content.contains("completed"));

        let missing = f
            .run(json!([{"action": "status", "agent_id": "nope"}]))
            .await;
        assert!(!missing.success);
        assert!(missing.content.contains("'nope'"), "{}", missing.content);
    }

    #[tokio::test]
    async fn terminate_reports_whether_an_agent_was_running() {
        let f = Fixture::new(MockRunner::default()).await;
        let out = f
            .run(json!([
                {"action": "terminate", "agent_id": "running"},
                {"action": "terminate", "agent_id": "gone"}
            ]))
            .await;
        assert!(!out.success);
        assert!(out.content.contains("signal sent to agent 'running'"));
        assert!(
            out.content
                .contains("No running agent found with id 'gone'")
        );
        assert_eq!(*f.runner.cancelled.lock().unwrap(), ["running", "gone"]);
    }
}
