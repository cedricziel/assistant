//! The `code` action: a workflow step's Python, run in a [`CodeSandbox`].

use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};
use tracing::warn;
use uuid::Uuid;

use assistant_core::nested_tools::{NestedSession, NestedSummary};
use assistant_core::permission::{Outcome, PermissionPolicy, PermissionRequest};
use assistant_core::types::conversation::{ExecutionContext, Interface};
use assistant_core::types::permissions::LimitsConfig;
use assistant_core::{CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult};

use crate::action::{WorkflowActionExecutor, WorkflowActionInput, WorkflowActionResult};

/// The tool whose permission rules also govern code steps.
const RUN_CODE_TOOL: &str = "run-code";

/// Calls listed in a step's note. One run may make far more.
const MAX_NOTED_CALLS: usize = 200;

/// Characters of a tool's name in that list.
const MAX_NOTED_NAME_CHARS: usize = 100;

/// Where a code step gets the tools its code may call.
#[async_trait]
pub trait CodeStepTools: Send + Sync {
    /// The tools for one step of `run_id`, until the session is finished or
    /// dropped.
    async fn open(&self, run_id: Uuid) -> Box<dyn NestedSession>;
}

/// Executes `code` action nodes.
pub struct CodeActionExecutor {
    sandbox: Option<Arc<dyn CodeSandbox>>,
    limits: LimitsConfig,
    policy: PermissionPolicy,
    agent_id: String,
    tools: Option<Arc<dyn CodeStepTools>>,
}

impl CodeActionExecutor {
    /// A step runs only if `policy`, the organization's, allows `run-code`.
    /// Without a `sandbox` every code step fails and says why.
    pub fn new(
        sandbox: Option<Arc<dyn CodeSandbox>>,
        limits: &LimitsConfig,
        policy: PermissionPolicy,
        agent_id: impl Into<String>,
    ) -> Self {
        Self {
            sandbox,
            limits: limits.clone(),
            policy,
            agent_id: agent_id.into(),
            tools: None,
        }
    }

    /// Let a step's code call `tools`. Without this it has none.
    pub fn with_tools(mut self, tools: Arc<dyn CodeStepTools>) -> Self {
        self.tools = Some(tools);
        self
    }

    /// Why the organization's rules keep `code` from running, if they do.
    ///
    /// The step is judged as a `run-code` call that cannot prompt anyone. It
    /// names no user, so no saved rule applies.
    async fn refusal(&self, code: &str, run_id: Uuid) -> Option<String> {
        let ctx = ExecutionContext {
            conversation_id: run_id,
            agent_id: self.agent_id.clone(),
            turn: 0,
            interface: Interface::Scheduler,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        };
        let resolution = self
            .policy
            .evaluate(&PermissionRequest {
                tool_name: RUN_CODE_TOOL,
                params: &json!({ "code": code }),
                ctx: &ctx,
                requires_confirmation: false,
                task_context: None,
            })
            .await;
        let why = match resolution.outcome {
            Outcome::Allow => return None,
            Outcome::Deny => "forbid running code",
            Outcome::Ask => "require approval to run code, which a workflow cannot ask for",
        };
        Some(format!(
            "The organization's permission rules {why}, so the code did not run ({}).",
            resolution.decision.reason
        ))
    }
}

#[async_trait]
impl WorkflowActionExecutor for CodeActionExecutor {
    fn action_type(&self) -> &'static str {
        "code"
    }

    async fn execute(&self, input: WorkflowActionInput) -> Result<WorkflowActionResult> {
        let Some(code) = input.config.get("code").and_then(Value::as_str) else {
            return Ok(WorkflowActionResult::failure("config.code is missing"));
        };
        if let Some(refusal) = self.refusal(code, input.run_id).await {
            return Ok(WorkflowActionResult::failure(refusal));
        }
        let Some(sandbox) = &self.sandbox else {
            return Ok(WorkflowActionResult::failure(
                "The sandbox is unavailable on this server, so the code did not run.",
            ));
        };
        let source = script(code, &input.trigger_payload, &input.step_outputs);
        let request = CodeRequest::new(source).with_limits(CodeLimits::from(&self.limits));
        let session = match &self.tools {
            Some(tools) => Some(tools.open(input.run_id).await),
            None => None,
        };
        let caller = session.as_ref().map(|session| session.caller());
        let ran = sandbox.run(request, caller).await;
        let nested = session.map(|session| session.finish()).unwrap_or_default();
        let mut result = match ran {
            Ok(outcome) => self.report(outcome),
            Err(e) => {
                warn!(run_id = %input.run_id, node_id = %input.node_id, error = %e,
                    "the code sandbox failed");
                WorkflowActionResult::failure(format!("The sandbox failed: {e:#}"))
            }
        };
        self.note_calls(&mut result, &nested);
        Ok(result)
    }
}

impl CodeActionExecutor {
    /// The step's edge, its note and, on success, `result` as its output.
    fn report(&self, outcome: CodeOutcome) -> WorkflowActionResult {
        let mut notes = Vec::new();
        match &outcome.status {
            CodeStatus::Completed | CodeStatus::Failed { .. } => {}
            CodeStatus::LimitExceeded(limit) => notes.push(self.limits.code_limit_notice(*limit)),
            CodeStatus::Busy => {
                return WorkflowActionResult::failure(
                    "The sandbox is busy, so the code did not run.",
                );
            }
        }
        for (label, stream) in [("stdout", &outcome.stdout), ("stderr", &outcome.stderr)] {
            if !stream.is_empty() {
                notes.push(self.limits.code_output_section(label, stream));
            }
        }
        if let CodeStatus::Failed { traceback } = &outcome.status {
            notes.push(self.limits.code_output_section("traceback", traceback));
            notes.push(
                "Line numbers in the traceback are 1 higher than in the step's code.".to_string(),
            );
        }

        let mut returned = None;
        if outcome.status == CodeStatus::Completed {
            match self.step_output(outcome.result) {
                Ok(output) => returned = Some(output),
                Err(why) => notes.push(why),
            }
        }

        if notes.is_empty() {
            notes.push("code completed".to_string());
        }
        let note = notes.join("\n\n");
        match returned {
            Some(output) => WorkflowActionResult {
                output,
                ..WorkflowActionResult::success(note)
            },
            None => WorkflowActionResult::failure(note),
        }
    }

    /// Add what the code called to the step's note. The output, which later
    /// steps read, stays the script's `result` alone.
    fn note_calls(&self, result: &mut WorkflowActionResult, nested: &NestedSummary) {
        let mut sections = Vec::new();
        if !nested.calls.is_empty() {
            let mut lines: Vec<String> = nested
                .calls
                .iter()
                .take(MAX_NOTED_CALLS)
                .map(|call| {
                    let millis = call.duration.as_millis();
                    format!(
                        "- {}: {} ({millis} ms)",
                        noted_name(&call.tool),
                        call.status
                    )
                })
                .collect();
            let unlisted = nested.calls.len().saturating_sub(MAX_NOTED_CALLS);
            if unlisted > 0 {
                lines.push(format!("{unlisted} more calls are not listed."));
            }
            sections.push(format!("tool calls:\n{}", lines.join("\n")));
        }
        if nested.discarded_files > 0 {
            sections.push(format!(
                "{} files from tool calls were not kept: a workflow step keeps no files.",
                nested.discarded_files
            ));
        }
        if sections.is_empty() {
            return;
        }
        let note = result.note.iter().chain(&sections).cloned();
        result.note = Some(note.collect::<Vec<_>>().join("\n\n"));
    }

    /// The step output the script's `result` stands for, or why it cannot be
    /// one.
    fn step_output(&self, result: ScriptResult) -> Result<Option<Value>, String> {
        match result {
            ScriptResult::Unset => Ok(None),
            ScriptResult::Json(value) => {
                let chars = value.to_string().chars().count();
                let cap = self.limits.code_max_output_chars;
                if chars > cap {
                    return Err(format!(
                        "The result is {chars} characters of JSON, over the limit of {cap} \
                         (code_max_output_chars). Return less data."
                    ));
                }
                Ok(Some(value))
            }
            ScriptResult::NotJson(why) => Err(self
                .limits
                .code_output_section("result", &format!("not returned, it is not JSON: {why}"))),
        }
    }
}

/// A tool's name as one short line of a note. An MCP server chooses it, so it
/// may hold line breaks that would pass for further calls.
fn noted_name(name: &str) -> String {
    let mut chars = name.chars();
    let shown = chars.by_ref().take(MAX_NOTED_NAME_CHARS);
    let mut noted: String = shown.flat_map(char::escape_debug).collect();
    if chars.next().is_some() {
        noted.push('…');
    }
    noted
}

/// The step's code behind one line that binds `trigger` and `steps`.
///
/// Both are untrusted. They travel as Base64, whose alphabet cannot end the
/// string literal, so no value in them can change the code.
fn script(code: &str, trigger: &Value, steps: &Map<String, Value>) -> String {
    let data = STANDARD.encode(json!([trigger, steps]).to_string());
    format!(
        "import base64, json; trigger, steps = \
         json.loads(base64.b64decode(\"{data}\")); del base64, json\n{code}"
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use base64::engine::general_purpose::STANDARD;
    use serde_json::{Value, json};
    use tokio::sync::watch;
    use uuid::Uuid;

    use assistant_core::identity::UserId;
    use assistant_core::nested_tools::{
        ApprovalWaits, NestedCall, NestedSummary, NestedTool, NestedToolCaller, NestedToolError,
    };
    use assistant_core::permission::{Rule, UserRuleSource, UserRules};
    use assistant_core::types::permissions::PermissionsConfig;
    use assistant_core::{CodeLimit, CodeOutcome, CodeRequest, CodeStatus, ScriptResult};
    use assistant_test_support::ScriptedCodeSandbox;

    use super::*;

    fn input(code: &str, trigger: Value, steps: Value) -> WorkflowActionInput {
        WorkflowActionInput {
            run_id: Uuid::nil(),
            workflow_id: Uuid::nil(),
            node_id: "transform".to_string(),
            config: json!({"type": "code", "code": code}),
            trigger_payload: trigger,
            step_outputs: steps.as_object().cloned().unwrap_or_default(),
        }
    }

    /// An executor for an organization without permission rules of its own.
    fn executor(
        sandbox: Option<Arc<dyn CodeSandbox>>,
        limits: &LimitsConfig,
    ) -> CodeActionExecutor {
        CodeActionExecutor::new(sandbox, limits, PermissionPolicy::default(), "default")
    }

    /// Run `code` under `policy`. Returns the step result and whether the code
    /// reached the sandbox.
    async fn run_under(policy: PermissionPolicy, code: &str) -> (WorkflowActionResult, bool) {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
        let result = CodeActionExecutor::new(
            Some(sandbox.clone()),
            &LimitsConfig::default(),
            policy,
            "default",
        )
        .execute(input(code, json!({}), json!({})))
        .await
        .unwrap();
        (result, !sandbox.requests().is_empty())
    }

    fn org_rules(deny: &[&str], ask: &[&str]) -> PermissionPolicy {
        let parse = |rules: &[&str]| {
            rules
                .iter()
                .map(|rule| rule.parse::<Rule>().unwrap())
                .collect()
        };
        PermissionPolicy::from_config(&PermissionsConfig {
            deny: parse(deny),
            ask: parse(ask),
            ..PermissionsConfig::default()
        })
    }

    /// Run `print(1)` against a sandbox that answers with `outcome`.
    async fn execute(outcome: CodeOutcome, limits: LimitsConfig) -> WorkflowActionResult {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(outcome));
        executor(Some(sandbox), &limits)
            .execute(input("print(1)", json!({}), json!({})))
            .await
            .unwrap()
    }

    /// The request the sandbox got for a step with this code and data.
    async fn request_for(code: &str, trigger: Value, steps: Value) -> CodeRequest {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
        executor(Some(sandbox.clone()), &LimitsConfig::default())
            .execute(input(code, trigger, steps))
            .await
            .unwrap();
        sandbox.requests().remove(0)
    }

    /// Split a script into the data its first line binds and the rest.
    fn split_script(script: &str) -> (Value, &str) {
        let (preamble, code) = script.split_once('\n').expect("a preamble line");
        let data = preamble
            .strip_prefix("import base64, json; trigger, steps = json.loads(base64.b64decode(\"")
            .and_then(|rest| rest.strip_suffix("\")); del base64, json"))
            .unwrap_or_else(|| panic!("unexpected preamble: {preamble}"));
        assert!(
            data.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)),
            "data must not be able to end the string literal: {data}"
        );
        let decoded = STANDARD.decode(data).expect("base64");
        (serde_json::from_slice(&decoded).expect("json"), code)
    }

    #[tokio::test]
    async fn a_completed_run_takes_success_with_result_as_the_step_output() {
        let result = execute(
            CodeOutcome {
                result: ScriptResult::Json(json!({"n": 1})),
                ..CodeOutcome::default()
            },
            LimitsConfig::default(),
        )
        .await;

        assert_eq!(result.outcome_label, "success");
        assert_eq!(result.output, Some(json!({"n": 1})));
    }

    #[tokio::test]
    async fn the_code_runs_under_the_configured_limits() {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
        let limits = LimitsConfig {
            code_max_instructions: 7,
            code_max_active_secs: 8,
            code_max_memory_mb: 9,
            ..LimitsConfig::default()
        };

        executor(Some(sandbox.clone()), &limits)
            .execute(input("print(1)", json!({}), json!({})))
            .await
            .unwrap();

        let requests = sandbox.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].limits.max_instructions, 7);
        assert_eq!(requests[0].limits.max_active_time.as_secs(), 8);
        assert_eq!(requests[0].limits.max_memory_bytes, 9 * 1024 * 1024);
    }

    #[tokio::test]
    async fn trigger_and_steps_reach_the_script_as_data_not_code() {
        let hostile = json!({
            "quotes": "\"); import os #  ''' \"\"\"",
            "backslashes": "\\ \\n \\\" C:\\temp\\",
            "newlines": "a\nimport os\r\n\u{2028}b",
            "nan_like": ["NaN", "Infinity", "-Infinity", "nan", null, 1e308, u64::MAX],
            "nul": "\u{0}",
            "\"); evil()\n": true,
        });
        let steps = json!({"fetch\"\n": hostile.clone()});
        let code = "result = steps\nprint(trigger['quotes'])";

        let request = request_for(code, hostile.clone(), steps.clone()).await;

        let (data, rest) = split_script(&request.code);
        assert_eq!(data, json!([hostile, steps]));
        assert_eq!(rest, code, "the step's code is passed on unchanged");
    }

    fn assert_failed(result: &WorkflowActionResult, note: &str) {
        assert_eq!(result.outcome_label, "failure");
        assert_eq!(result.note.as_deref(), Some(note));
        assert_eq!(result.output, None, "a failed step records no output");
    }

    #[tokio::test]
    async fn without_a_sandbox_the_step_fails_and_says_why() {
        let result = executor(None, &LimitsConfig::default())
            .execute(input("result = 1", json!({}), json!({})))
            .await
            .unwrap();

        assert_failed(
            &result,
            "The sandbox is unavailable on this server, so the code did not run.",
        );
    }

    #[tokio::test]
    async fn a_script_that_raises_takes_failure_and_records_the_traceback() {
        let result = execute(
            CodeOutcome {
                status: CodeStatus::Failed {
                    traceback: "ZeroDivisionError: division by zero\n".into(),
                },
                stdout: "before\n".into(),
                result: ScriptResult::Json(json!(1)),
                ..CodeOutcome::default()
            },
            LimitsConfig::default(),
        )
        .await;

        assert_failed(
            &result,
            "stdout:\nbefore\n\ntraceback:\nZeroDivisionError: division by zero\n\n\
             Line numbers in the traceback are 1 higher than in the step's code.",
        );
    }

    #[tokio::test]
    async fn a_run_stopped_at_a_limit_takes_failure_and_names_the_setting() {
        let limits = LimitsConfig {
            code_max_memory_mb: 9,
            ..LimitsConfig::default()
        };
        let result = execute(
            CodeOutcome {
                status: CodeStatus::LimitExceeded(CodeLimit::Memory),
                stderr: "warned\n".into(),
                ..CodeOutcome::default()
            },
            limits,
        )
        .await;

        assert_failed(
            &result,
            "The run was stopped at its memory limit (code_max_memory_mb = 9). \
             Process the data in smaller pieces.\n\nstderr:\nwarned",
        );
    }

    #[tokio::test]
    async fn a_result_over_the_output_limit_fails_the_step() {
        let limits = || LimitsConfig {
            code_max_output_chars: 6,
            ..LimitsConfig::default()
        };
        let returning = |text: &str| CodeOutcome {
            result: ScriptResult::Json(json!(text)),
            ..CodeOutcome::default()
        };

        // Measured as JSON, quotes included, in characters and not bytes.
        let at_the_limit = execute(returning("éééé"), limits()).await;
        let over = execute(returning("ééééé"), limits()).await;

        assert_eq!(at_the_limit.output, Some(json!("éééé")));
        assert_failed(
            &over,
            "The result is 7 characters of JSON, over the limit of 6 \
             (code_max_output_chars). Return less data.",
        );
    }

    #[tokio::test]
    async fn printed_output_is_kept_in_the_note_cut_to_its_tail() {
        let result = execute(
            CodeOutcome {
                stdout: "0123456789".into(),
                ..CodeOutcome::default()
            },
            LimitsConfig {
                code_max_output_chars: 4,
                ..LimitsConfig::default()
            },
        )
        .await;

        assert_eq!(result.outcome_label, "success");
        assert_eq!(
            result.note.as_deref(),
            Some("[stdout truncated — showing last 4 of 10 chars]\nstdout:\n6789")
        );
        assert_eq!(result.output, None, "no `result`, no output");
    }

    #[tokio::test]
    async fn a_result_that_is_not_json_fails_the_step() {
        let result = execute(
            CodeOutcome {
                result: ScriptResult::NotJson("set is not JSON serializable".into()),
                ..CodeOutcome::default()
            },
            LimitsConfig::default(),
        )
        .await;

        assert_failed(
            &result,
            "result:\nnot returned, it is not JSON: set is not JSON serializable",
        );
    }

    #[tokio::test]
    async fn a_busy_sandbox_fails_the_step() {
        let result = execute(
            CodeOutcome {
                status: CodeStatus::Busy,
                ..CodeOutcome::default()
            },
            LimitsConfig::default(),
        )
        .await;

        assert_failed(&result, "The sandbox is busy, so the code did not run.");
    }

    #[tokio::test]
    async fn a_failure_of_the_sandbox_itself_fails_the_step() {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_failure("engine crashed"));

        let result = executor(Some(sandbox), &LimitsConfig::default())
            .execute(input("result = 1", json!({}), json!({})))
            .await
            .unwrap();

        assert_failed(&result, "The sandbox failed: engine crashed");
    }

    #[tokio::test]
    async fn an_organization_deny_rule_for_run_code_keeps_the_step_out_of_the_sandbox() {
        for rule in ["run-code", "run-*", "*", "run-code(*)"] {
            let (result, reached) = run_under(org_rules(&[rule], &[]), "print(1)").await;

            assert!(!reached, "{rule} must keep the code out of the sandbox");
            assert_failed(
                &result,
                &format!(
                    "The organization's permission rules forbid running code, so the code did \
                     not run (denied by rule {rule})."
                ),
            );
        }
    }

    #[tokio::test]
    async fn a_deny_rule_for_another_tool_does_not_stop_code_steps() {
        let policy = org_rules(&["run-shell", "bash", "run", "run-code-2"], &["web-fetch"]);

        let (result, reached) = run_under(policy, "print(1)").await;

        assert!(reached);
        assert_eq!(result.outcome_label, "success");
    }

    #[tokio::test]
    async fn a_deny_rule_with_a_pattern_stops_only_code_it_matches() {
        let rule = "run-code(*import os*)";

        let (blocked, reached) = run_under(org_rules(&[rule], &[]), "import os").await;
        assert!(!reached);
        assert_eq!(blocked.outcome_label, "failure");

        let (allowed, reached) = run_under(org_rules(&[rule], &[]), "print(1)").await;
        assert!(reached);
        assert_eq!(allowed.outcome_label, "success");
    }

    #[tokio::test]
    async fn an_ask_rule_for_run_code_fails_the_step_as_nobody_can_be_asked() {
        let (result, reached) = run_under(org_rules(&[], &["run-code"]), "print(1)").await;

        assert!(!reached);
        assert_failed(
            &result,
            "The organization's permission rules require approval to run code, which a \
             workflow cannot ask for, so the code did not run (ask rule run-code matched).",
        );
    }

    #[tokio::test]
    async fn a_users_saved_rules_do_not_apply_to_code_steps() {
        struct DenyRunCode;

        #[async_trait]
        impl UserRuleSource for DenyRunCode {
            async fn rules_for(&self, _user_id: &UserId) -> UserRules {
                UserRules {
                    allow: Vec::new(),
                    deny: vec![Rule::new("run-code", None)],
                }
            }
        }

        let policy = PermissionPolicy::default().with_user_rules(Arc::new(DenyRunCode));

        let (result, reached) = run_under(policy, "print(1)").await;

        assert!(reached);
        assert_eq!(result.outcome_label, "success");
    }

    /// A caller that the sandbox fake is only handed.
    struct IdleCaller;

    #[async_trait]
    impl NestedToolCaller for IdleCaller {
        fn tools(&self) -> Vec<NestedTool> {
            Vec::new()
        }

        fn approval_waits(&self) -> watch::Receiver<usize> {
            ApprovalWaits::default().subscribe()
        }

        async fn call(
            &self,
            name: &str,
            _params: Map<String, Value>,
        ) -> Result<Value, NestedToolError> {
            Err(NestedToolError::Unknown(name.to_string()))
        }
    }

    /// Opens sessions that report `summary`, and counts them.
    struct FakeTools {
        caller: Arc<dyn NestedToolCaller>,
        summary: NestedSummary,
        opened: Mutex<Vec<Uuid>>,
        finished: Arc<AtomicUsize>,
    }

    struct FakeSession {
        caller: Arc<dyn NestedToolCaller>,
        summary: NestedSummary,
        finished: Arc<AtomicUsize>,
    }

    impl NestedSession for FakeSession {
        fn caller(&self) -> Arc<dyn NestedToolCaller> {
            self.caller.clone()
        }

        fn finish(self: Box<Self>) -> NestedSummary {
            self.finished.fetch_add(1, Ordering::SeqCst);
            self.summary
        }
    }

    #[async_trait]
    impl CodeStepTools for FakeTools {
        async fn open(&self, run_id: Uuid) -> Box<dyn NestedSession> {
            self.opened.lock().unwrap().push(run_id);
            Box::new(FakeSession {
                caller: self.caller.clone(),
                summary: self.summary.clone(),
                finished: self.finished.clone(),
            })
        }
    }

    fn fake_tools(calls: &[(&str, &'static str, u64)], discarded_files: usize) -> Arc<FakeTools> {
        Arc::new(FakeTools {
            caller: Arc::new(IdleCaller),
            summary: NestedSummary {
                calls: calls
                    .iter()
                    .map(|&(tool, status, millis)| NestedCall {
                        tool: tool.to_string(),
                        status,
                        duration: Duration::from_millis(millis),
                    })
                    .collect(),
                discarded_files,
            },
            opened: Mutex::default(),
            finished: Arc::default(),
        })
    }

    async fn execute_with_tools(
        sandbox: ScriptedCodeSandbox,
        tools: Arc<FakeTools>,
    ) -> (WorkflowActionResult, Arc<ScriptedCodeSandbox>) {
        let sandbox = Arc::new(sandbox);
        let result = executor(Some(sandbox.clone()), &LimitsConfig::default())
            .with_tools(tools)
            .execute(input("print(1)", json!({}), json!({})))
            .await
            .unwrap();
        (result, sandbox)
    }

    #[tokio::test]
    async fn a_step_hands_its_tools_to_the_sandbox_and_notes_each_call() {
        let tools = fake_tools(&[("web-fetch", "ok", 12), ("bash", "denied", 0)], 0);
        let returning = CodeOutcome {
            result: ScriptResult::Json(json!(1)),
            ..CodeOutcome::default()
        };

        let (result, sandbox) = execute_with_tools(
            ScriptedCodeSandbox::new().with_outcome(returning),
            tools.clone(),
        )
        .await;

        let handed = sandbox.tool_callers().remove(0).expect("a caller");
        assert!(Arc::ptr_eq(&handed, &tools.caller));
        assert_eq!(*tools.opened.lock().unwrap(), [Uuid::nil()]);
        assert_eq!(tools.finished.load(Ordering::SeqCst), 1);
        assert_eq!(
            result.note.as_deref(),
            Some("code completed\n\ntool calls:\n- web-fetch: ok (12 ms)\n- bash: denied (0 ms)")
        );
        assert_eq!(result.output, Some(json!(1)), "the calls are not output");
    }

    #[tokio::test]
    async fn calls_are_noted_however_the_run_ends() {
        let stopped = CodeOutcome {
            status: CodeStatus::LimitExceeded(CodeLimit::ActiveTime),
            ..CodeOutcome::default()
        };
        for sandbox in [
            ScriptedCodeSandbox::new().with_outcome(stopped),
            ScriptedCodeSandbox::new().with_failure("engine gone"),
        ] {
            let tools = fake_tools(&[("web-fetch", "cancelled", 5)], 0);

            let (result, _) = execute_with_tools(sandbox, tools.clone()).await;

            assert_eq!(result.outcome_label, "failure");
            let note = result.note.unwrap();
            assert!(
                note.ends_with("\n\ntool calls:\n- web-fetch: cancelled (5 ms)"),
                "{note}"
            );
            assert_eq!(tools.finished.load(Ordering::SeqCst), 1);
        }
    }

    #[tokio::test]
    async fn dropped_files_are_mentioned_and_a_long_list_of_calls_is_cut() {
        let calls = vec![("web-fetch", "ok", 1); 203];
        let tools = fake_tools(&calls, 2);
        let sandbox = ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default());

        let (result, _) = execute_with_tools(sandbox, tools).await;

        let note = result.note.unwrap();
        assert_eq!(note.matches("- web-fetch: ok").count(), 200);
        assert!(note.contains("\n3 more calls are not listed."), "{note}");
        assert!(
            note.ends_with(
                "2 files from tool calls were not kept: a workflow step keeps no files."
            ),
            "{note}"
        );
    }

    #[tokio::test]
    async fn a_tool_name_takes_one_short_line_of_the_note() {
        // An MCP server names its tools.
        let forged = "x: ok (1 ms)\n- bash\r\u{2028}\u{202e}";
        let long = "n".repeat(500);
        let tools = fake_tools(&[(forged, "denied", 2), (&long, "ok", 3)], 0);
        let sandbox = ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default());

        let (result, _) = execute_with_tools(sandbox, tools).await;

        let note = result.note.unwrap();
        let listed: Vec<&str> = note
            .split("tool calls:\n")
            .nth(1)
            .unwrap()
            .lines()
            .collect();
        assert_eq!(
            listed,
            [
                r"- x: ok (1 ms)\n- bash\r\u{2028}\u{202e}: denied (2 ms)".to_string(),
                format!("- {}…: ok (3 ms)", "n".repeat(100)),
            ]
        );
    }

    #[tokio::test]
    async fn no_tools_are_opened_for_code_that_does_not_run() {
        let tools = fake_tools(&[], 0);
        let sandbox = Arc::new(ScriptedCodeSandbox::new());
        let limits = LimitsConfig::default();

        let refused = CodeActionExecutor::new(
            Some(sandbox.clone()),
            &limits,
            org_rules(&["run-code"], &[]),
            "default",
        )
        .with_tools(tools.clone());
        let without_sandbox = executor(None, &limits).with_tools(tools.clone());
        for step in [refused, without_sandbox] {
            step.execute(input("print(1)", json!({}), json!({})))
                .await
                .unwrap();
        }

        assert!(tools.opened.lock().unwrap().is_empty());
        assert!(sandbox.requests().is_empty());
    }
}
