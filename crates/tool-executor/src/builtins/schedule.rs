//! Builtin handler for the `schedule` tool: create, list and change scheduled
//! prompt tasks.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use cron::Schedule;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use assistant_core::clock::{Clock, SystemClock};
use assistant_core::tool_render::ToolRenderData;
use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{ToolHandler, ToolOutput};
use assistant_storage::{ScheduledTask, ScheduledTaskStore, StorageLayer, TaskChanges};

use super::operations::{self, Report};
use super::render_table::{Column, data_table};

/// Columns of the `data_table` published by a call that only lists tasks.
const COLUMNS: &[Column] = &[
    ("name", "Name"),
    ("status", "Status"),
    ("mode", "Mode"),
    ("schedule", "Schedule"),
    ("next_run", "Next run"),
    ("last_run", "Last run"),
];

pub struct ScheduleHandler {
    storage: Arc<StorageLayer>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Operation {
    Create {
        name: String,
        prompt: String,
        cron_expr: Option<String>,
        run_at: Option<String>,
        #[serde(default)]
        once: bool,
    },
    List {
        #[serde(default)]
        enabled_only: bool,
    },
    Update {
        task: String,
        name: Option<String>,
        prompt: Option<String>,
        cron_expr: Option<String>,
        run_at: Option<String>,
        once: Option<bool>,
    },
    Pause {
        task: String,
    },
    Resume {
        task: String,
    },
    Run {
        task: String,
    },
    Delete {
        task: String,
    },
}

impl ScheduleHandler {
    pub fn new(storage: Arc<StorageLayer>) -> Self {
        Self { storage }
    }
}

/// When a task runs.
struct Timing {
    /// Empty for a task that runs at one fixed time.
    cron_expr: String,
    next_run: Option<DateTime<Utc>>,
}

impl Timing {
    /// `None` when neither is given. The error is for the model.
    fn parse(cron_expr: Option<&str>, run_at: Option<&str>) -> Result<Option<Self>, String> {
        match (cron_expr, run_at) {
            (None, None) => Ok(None),
            (Some(_), Some(_)) => Err("Give either `cron_expr` or `run_at`, not both.".into()),
            (Some(expr), None) => {
                // A 5-field expression needs a seconds field in front.
                let extended = format!("0 {expr}");
                let (schedule, expr) = Schedule::from_str(expr)
                    .map(|s| (s, expr.to_string()))
                    .or_else(|e| {
                        Schedule::from_str(&extended)
                            .map(|s| (s, extended))
                            .map_err(|_| format!("Invalid cron expression '{expr}': {e}"))
                    })?;
                Ok(Some(Self {
                    next_run: schedule.upcoming(Utc).next(),
                    cron_expr: expr,
                }))
            }
            (None, Some(raw)) => {
                let at: DateTime<Utc> = raw
                    .parse()
                    .map_err(|e| format!("Invalid ISO 8601 datetime '{raw}': {e}"))?;
                if at <= SystemClock.now() {
                    return Err(format!("run_at '{raw}' is in the past."));
                }
                Ok(Some(Self {
                    cron_expr: String::new(),
                    next_run: Some(at),
                }))
            }
        }
    }
}

/// Find a task by ID or, ignoring case, by name.
async fn find(store: &dyn ScheduledTaskStore, task: &str) -> Result<ScheduledTask, String> {
    let id = Uuid::parse_str(task).ok();
    let mut found: Vec<ScheduledTask> = store
        .list_all()
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|t| id == Some(t.id) || t.name.to_lowercase() == task.to_lowercase())
        .collect();
    if found.len() > 1 {
        let ids: Vec<String> = found.iter().map(|t| t.id.to_string()).collect();
        return Err(format!(
            "Several tasks are named '{task}'; use an id: {}",
            ids.join(", ")
        ));
    }
    found
        .pop()
        .ok_or_else(|| format!("No scheduled task found with id or name '{task}'."))
}

/// Apply `changes` and describe the task as it is now.
async fn change(
    store: &dyn ScheduledTaskStore,
    task: &ScheduledTask,
    changes: TaskChanges,
) -> Result<String, String> {
    match store.update(task.id, &changes).await {
        Ok(true) => Ok(describe(&find(store, &task.id.to_string()).await?)),
        Ok(false) => Err(format!("Task {} no longer exists.", task.id)),
        Err(e) => Err(e.to_string()),
    }
}

/// Run one operation. The error is for the model.
async fn apply(store: &dyn ScheduledTaskStore, operation: Operation) -> Result<String, String> {
    match operation {
        Operation::List { enabled_only } => Ok(describe_all(&list(store, enabled_only).await?)),
        Operation::Create {
            name,
            prompt,
            cron_expr,
            run_at,
            once,
        } => {
            let timing = Timing::parse(cron_expr.as_deref(), run_at.as_deref())?
                .ok_or("Give either `cron_expr` (recurring) or `run_at` (one-shot).")?;
            let once = once || timing.cron_expr.is_empty();
            let id = store
                .insert(&name, &timing.cron_expr, &prompt, once, timing.next_run)
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Created.\n{}",
                describe(&find(store, &id.to_string()).await?)
            ))
        }
        Operation::Update {
            task,
            name,
            prompt,
            cron_expr,
            run_at,
            once,
        } => {
            let task = find(store, &task).await?;
            let mut changes = TaskChanges {
                name,
                prompt,
                once,
                ..TaskChanges::default()
            };
            if let Some(timing) = Timing::parse(cron_expr.as_deref(), run_at.as_deref())? {
                let was_one_shot = task.cron_expr.is_empty();
                let one_shot = timing.cron_expr.is_empty();
                changes.once = Some(one_shot || once.unwrap_or(task.once && !was_one_shot));
                changes.cron_expr = Some(timing.cron_expr);
                changes.next_run = timing.next_run;
                // A finished one-shot is disabled too, but nobody paused it.
                if !task.enabled && task.next_run.is_none() {
                    changes.enabled = Some(true);
                }
            } else if task.cron_expr.is_empty() {
                changes.once = None;
            }
            Ok(format!(
                "Updated.\n{}",
                change(store, &task, changes).await?
            ))
        }
        Operation::Pause { task } => {
            let task = find(store, &task).await?;
            let changes = TaskChanges {
                enabled: Some(false),
                ..TaskChanges::default()
            };
            Ok(format!("Paused.\n{}", change(store, &task, changes).await?))
        }
        Operation::Resume { task } => {
            let task = find(store, &task).await?;
            let next_run = if task.cron_expr.is_empty() {
                task.next_run
            } else {
                Timing::parse(Some(&task.cron_expr), None)?.and_then(|t| t.next_run)
            };
            if next_run.is_none_or(|at| at <= SystemClock.now()) {
                return Err(format!(
                    "Task '{}' has no future run. Update it with a new `run_at` or `cron_expr` \
                     first.",
                    task.name
                ));
            }
            let changes = TaskChanges {
                enabled: Some(true),
                next_run,
                ..TaskChanges::default()
            };
            Ok(format!(
                "Resumed.\n{}",
                change(store, &task, changes).await?
            ))
        }
        Operation::Run { task } => {
            let task = find(store, &task).await?;
            if !task.enabled {
                return Err(format!("Task '{}' is paused. Resume it first.", task.name));
            }
            let changes = TaskChanges {
                next_run: Some(SystemClock.now()),
                ..TaskChanges::default()
            };
            change(store, &task, changes).await?;
            let mut message = format!("Task '{}' starts at the scheduler's next check.", task.name);
            if task.once {
                message.push_str(&format!(
                    " It runs only once, so this replaces the run planned for {}.",
                    time_or(task.next_run, "later")
                ));
            }
            Ok(message)
        }
        Operation::Delete { task } => {
            let task = find(store, &task).await?;
            store.delete(task.id).await.map_err(|e| e.to_string())?;
            Ok(format!("Deleted task '{}' ({}).", task.name, task.id))
        }
    }
}

async fn list(
    store: &dyn ScheduledTaskStore,
    enabled_only: bool,
) -> Result<Vec<ScheduledTask>, String> {
    let mut tasks = store.list_all().await.map_err(|e| e.to_string())?;
    tasks.retain(|t| t.enabled || !enabled_only);
    Ok(tasks)
}

fn status(task: &ScheduledTask) -> &'static str {
    if task.enabled { "enabled" } else { "paused" }
}

fn mode(task: &ScheduledTask) -> &'static str {
    if task.once { "once" } else { "recurring" }
}

fn timing(task: &ScheduledTask) -> String {
    if task.cron_expr.is_empty() {
        "one-shot (run_at)".to_string()
    } else {
        format!("cron: {}", task.cron_expr)
    }
}

fn time_or(time: Option<DateTime<Utc>>, none: &str) -> String {
    time.map_or_else(|| none.to_string(), |t| t.to_rfc3339())
}

fn describe(task: &ScheduledTask) -> String {
    format!(
        "- **{}** (id: {})\n  Status: {} | Mode: {} | {}\n  Next run: {} | Last run: {}\n  Prompt: {}",
        task.name,
        task.id,
        status(task),
        mode(task),
        timing(task),
        time_or(task.next_run, "none"),
        time_or(task.last_run, "never"),
        task.prompt
    )
}

fn describe_all(tasks: &[ScheduledTask]) -> String {
    if tasks.is_empty() {
        return "No scheduled tasks found.".to_string();
    }
    let tasks: Vec<String> = tasks.iter().map(describe).collect();
    format!(
        "Found {} scheduled task(s):\n\n{}",
        tasks.len(),
        tasks.join("\n")
    )
}

fn table(tasks: &[ScheduledTask]) -> ToolRenderData {
    let rows = tasks
        .iter()
        .map(|task| {
            Map::from_iter(
                [
                    ("name", task.name.clone()),
                    ("status", status(task).to_string()),
                    ("mode", mode(task).to_string()),
                    ("schedule", timing(task)),
                    ("next_run", time_or(task.next_run, "none")),
                    ("last_run", time_or(task.last_run, "never")),
                ]
                .map(|(key, value)| (key.to_string(), Value::String(value))),
            )
        })
        .collect();
    data_table(COLUMNS, rows)
}

#[async_trait]
impl ToolHandler for ScheduleHandler {
    fn name(&self) -> &str {
        "schedule"
    }

    fn description(&self) -> &str {
        "Manage prompts that run later or on a schedule. One call takes several operations; they \
         run in order, and each succeeds or fails on its own. create: needs name, prompt and \
         either cron_expr (recurring) or run_at (one time). list: all tasks with status and next \
         run. update: change any of a task's fields. pause, resume: stop a task and start it \
         again later. run: start a task now; a one-time task then skips its planned run. delete: remove a task for good."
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
                            "action": {"type": "string", "enum": ["create", "list", "update", "pause", "resume", "run", "delete"]},
                            "task": {"type": "string", "description": "update, pause, resume, run, delete: the task's id or name"},
                            "name": {"type": "string", "description": "create, update: task name"},
                            "prompt": {"type": "string", "description": "create, update: the prompt to run"},
                            "cron_expr": {"type": "string", "description": "create, update: cron expression in UTC: 5 fields, or 6 to 7 with seconds first"},
                            "run_at": {"type": "string", "description": "create, update: ISO 8601 time for a single run, e.g. 2026-03-01T09:00:00Z"},
                            "once": {"type": "boolean", "description": "create, update: with cron_expr, run on the next tick only (default: false)"},
                            "enabled_only": {"type": "boolean", "description": "list: leave out paused tasks (default: false)"}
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
        let store = self.storage.scheduled_task_store_for_agent(&ctx.agent_id);
        if let [Operation::List { enabled_only }] = operations.as_slice() {
            return Ok(match list(&store, *enabled_only).await {
                Ok(tasks) => ToolOutput::success(describe_all(&tasks)).with_render(table(&tasks)),
                Err(message) => ToolOutput::error(message),
            });
        }
        let mut report = Report::new(operations.len());
        for operation in operations {
            report.push(apply(&store, operation).await);
        }
        Ok(report.into_output())
    }
}

#[cfg(test)]
mod tests {
    use assistant_core::types::conversation::Interface;

    use super::*;

    struct Fixture {
        storage: Arc<StorageLayer>,
        handler: ScheduleHandler,
    }

    impl Fixture {
        async fn new() -> Self {
            let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
            let handler = ScheduleHandler::new(storage.clone());
            Self { storage, handler }
        }

        async fn run(&self, operations: Value) -> ToolOutput {
            let ctx = ExecutionContext {
                conversation_id: Uuid::new_v4(),
                agent_id: "default".to_string(),
                turn: 1,
                interface: Interface::Cli,
                interactive: false,
                run_id: None,
                allowed_tools: None,
                depth: 0,
                user_id: None,
                org_id: None,
                space_id: None,
            };
            let params = HashMap::from([("operations".to_string(), operations)]);
            self.handler.run(params, &ctx).await.unwrap()
        }

        /// Run one operation that must succeed.
        async fn ok(&self, operation: Value) -> String {
            let out = self.run(json!([operation])).await;
            assert!(out.success, "{operation}: {}", out.content);
            out.content
        }

        /// Run one operation that must fail, and return why it did.
        async fn err(&self, operation: Value) -> String {
            let out = self.run(json!([operation])).await;
            assert!(!out.success, "{operation} was accepted");
            out.content
        }

        async fn create(&self, name: &str) {
            self.ok(json!({
                "action": "create", "name": name, "prompt": "p", "cron_expr": "0 9 * * *"
            }))
            .await;
        }

        async fn tasks(&self) -> Vec<ScheduledTask> {
            self.storage
                .scheduled_task_store()
                .list_all()
                .await
                .unwrap()
        }
    }

    fn in_hours(hours: i64) -> String {
        (Utc::now() + chrono::Duration::hours(hours)).to_rfc3339()
    }

    #[tokio::test]
    async fn creates_recurring_and_one_shot_tasks_in_one_call() {
        let f = Fixture::new().await;
        let out = f
            .run(json!([
                {"action": "create", "name": "daily", "prompt": "a", "cron_expr": "0 9 * * *"},
                {"action": "create", "name": "next", "prompt": "b", "cron_expr": "0 9 * * *", "once": true},
                {"action": "create", "name": "later", "prompt": "c", "run_at": in_hours(2)},
            ]))
            .await;
        assert!(out.success, "{}", out.content);
        let tasks = f.tasks().await;
        let shape: Vec<_> = tasks
            .iter()
            .map(|t| (t.name.as_str(), t.cron_expr.as_str(), t.once))
            .collect();
        assert_eq!(
            shape,
            [
                ("daily", "0 0 9 * * *", false),
                ("next", "0 0 9 * * *", true),
                ("later", "", true),
            ]
        );
        assert!(tasks.iter().all(|t| t.next_run > Some(Utc::now())));
    }

    #[tokio::test]
    async fn rejects_a_create_without_exactly_one_valid_time() {
        let f = Fixture::new().await;
        let create = |fields: Value| {
            let mut operation = json!({"action": "create", "name": "n", "prompt": "p"});
            for (key, value) in fields.as_object().unwrap() {
                operation[key] = value.clone();
            }
            operation
        };
        for (fields, reason) in [
            (json!({}), "Give either"),
            (
                json!({"cron_expr": "0 9 * * *", "run_at": in_hours(1)}),
                "not both",
            ),
            (json!({"cron_expr": "not a cron"}), "Invalid cron"),
            (json!({"run_at": "tomorrow"}), "Invalid ISO 8601"),
            (json!({"run_at": in_hours(-1)}), "past"),
        ] {
            let message = f.err(create(fields)).await;
            assert!(message.contains(reason), "{message}");
        }
        assert!(f.tasks().await.is_empty());
    }

    #[tokio::test]
    async fn a_failed_operation_does_not_stop_the_others() {
        let f = Fixture::new().await;
        let out = f
            .run(json!([
                {"action": "pause", "task": "nope"},
                {"action": "create", "name": "a", "prompt": "p", "cron_expr": "0 9 * * *"},
            ]))
            .await;
        assert!(!out.success);
        assert!(
            out.content.contains("operations[0] failed"),
            "{}",
            out.content
        );
        assert_eq!(f.tasks().await.len(), 1);
    }

    #[tokio::test]
    async fn update_changes_only_the_given_fields() {
        let f = Fixture::new().await;
        f.create("report").await;
        let before = f.tasks().await.remove(0);
        f.ok(json!({"action": "update", "task": "REPORT", "prompt": "new"}))
            .await;
        let after = f.tasks().await.remove(0);
        assert_eq!(after.prompt, "new");
        assert_eq!(
            (after.name, after.cron_expr, after.next_run, after.once),
            (before.name, before.cron_expr, before.next_run, before.once)
        );
    }

    #[tokio::test]
    async fn update_switches_between_one_shot_and_recurring() {
        let f = Fixture::new().await;
        f.create("t").await;
        f.ok(json!({"action": "update", "task": "t", "run_at": in_hours(3)}))
            .await;
        let task = f.tasks().await.remove(0);
        assert!(task.once && task.cron_expr.is_empty());

        f.ok(json!({"action": "update", "task": "t", "cron_expr": "0 7 * * *"}))
            .await;
        let task = f.tasks().await.remove(0);
        assert!(!task.once);
        assert_eq!(task.cron_expr, "0 0 7 * * *");
    }

    #[tokio::test]
    async fn pause_and_resume() {
        let f = Fixture::new().await;
        f.create("t").await;
        f.ok(json!({"action": "pause", "task": "t"})).await;
        assert!(!f.tasks().await[0].enabled);
        assert!(
            f.err(json!({"action": "run", "task": "t"}))
                .await
                .contains("paused")
        );
        f.ok(json!({"action": "resume", "task": "t"})).await;
        let task = f.tasks().await.remove(0);
        assert!(task.enabled && task.next_run > Some(Utc::now()));
    }

    #[tokio::test]
    async fn a_one_shot_whose_time_has_passed_cannot_be_resumed() {
        let f = Fixture::new().await;
        let past = Utc::now() - chrono::Duration::hours(1);
        let store = f.storage.scheduled_task_store();
        store.insert("t", "", "p", true, Some(past)).await.unwrap();
        f.ok(json!({"action": "pause", "task": "t"})).await;
        let message = f.err(json!({"action": "resume", "task": "t"})).await;
        assert!(message.contains("no future run"), "{message}");
        assert!(!f.tasks().await[0].enabled);
    }

    #[tokio::test]
    async fn a_one_shot_that_already_ran_can_be_rescheduled() {
        let f = Fixture::new().await;
        let store = f.storage.scheduled_task_store();
        let past = Utc::now() - chrono::Duration::hours(1);
        let id = store.insert("t", "", "p", true, Some(past)).await.unwrap();
        store.record_run(id, Utc::now(), None).await.unwrap();

        f.ok(json!({"action": "update", "task": "t", "run_at": in_hours(1)}))
            .await;
        let task = f.tasks().await.remove(0);
        assert!(task.enabled && task.next_run > Some(Utc::now()));
    }

    #[tokio::test]
    async fn rescheduling_a_paused_task_keeps_it_paused() {
        let f = Fixture::new().await;
        f.create("t").await;
        f.ok(json!({"action": "pause", "task": "t"})).await;
        f.ok(json!({"action": "update", "task": "t", "run_at": in_hours(1)}))
            .await;
        assert!(!f.tasks().await[0].enabled);
    }

    #[tokio::test]
    async fn running_a_one_shot_says_its_planned_run_is_replaced() {
        let f = Fixture::new().await;
        f.ok(json!({"action": "create", "name": "t", "prompt": "p", "run_at": in_hours(5)}))
            .await;
        let planned = f.tasks().await[0].next_run.unwrap().to_rfc3339();
        let message = f.ok(json!({"action": "run", "task": "t"})).await;
        assert!(message.contains(&planned), "{message}");
    }

    #[tokio::test]
    async fn run_makes_a_task_due_now() {
        let f = Fixture::new().await;
        f.create("t").await;
        f.ok(json!({"action": "run", "task": "t"})).await;
        let due = f.storage.scheduled_task_store().due_tasks(Utc::now()).await;
        assert_eq!(due.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn delete_by_id() {
        let f = Fixture::new().await;
        f.create("t").await;
        let id = f.tasks().await[0].id;
        f.ok(json!({"action": "delete", "task": id})).await;
        assert!(f.tasks().await.is_empty());
    }

    #[tokio::test]
    async fn an_ambiguous_name_is_not_guessed() {
        let f = Fixture::new().await;
        f.create("t").await;
        f.create("T").await;
        let message = f.err(json!({"action": "delete", "task": "t"})).await;
        for task in f.tasks().await {
            assert!(message.contains(&task.id.to_string()), "{message}");
        }
    }

    #[tokio::test]
    async fn list_can_leave_out_paused_tasks() {
        let f = Fixture::new().await;
        assert!(
            f.ok(json!({"action": "list"}))
                .await
                .contains("No scheduled")
        );
        f.create("active").await;
        f.create("stopped").await;
        f.ok(json!({"action": "pause", "task": "stopped"})).await;
        let all = f.ok(json!({"action": "list"})).await;
        assert!(all.contains("active") && all.contains("stopped"), "{all}");
        let enabled = f.ok(json!({"action": "list", "enabled_only": true})).await;
        assert!(!enabled.contains("stopped"), "{enabled}");
    }
}
