//! The `run-code` tool: Python the LLM wrote, run in a [`CodeSandbox`].

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use serde_json::{Value, json};
use tracing::warn;

use assistant_core::types::conversation::ExecutionContext;
use assistant_core::types::permissions::LimitsConfig;
use assistant_core::{
    CodeLimit, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult,
    ToolHandler, ToolOutput,
};
use assistant_tool_executor::ToolExecutor;

const RUN_CODE_TOOL: &str = "run-code";

/// Offer `run-code` on `executor` when there is a sandbox to run it in.
pub fn register_run_code(
    executor: &ToolExecutor,
    sandbox: Option<Arc<dyn CodeSandbox>>,
    limits: &LimitsConfig,
) {
    if let Some(sandbox) = sandbox {
        executor.register_ambient_tool(Arc::new(RunCodeHandler::new(sandbox, limits)));
    }
}

/// Runs the LLM's Python in a [`CodeSandbox`] under the organization's limits.
pub struct RunCodeHandler {
    sandbox: Arc<dyn CodeSandbox>,
    limits: LimitsConfig,
}

impl RunCodeHandler {
    pub fn new(sandbox: Arc<dyn CodeSandbox>, limits: &LimitsConfig) -> Self {
        Self {
            sandbox,
            limits: limits.clone(),
        }
    }

    /// The outcome as text the LLM can act on.
    fn report(&self, outcome: CodeOutcome) -> ToolOutput {
        let completed = outcome.status == CodeStatus::Completed;
        let mut parts = Vec::new();
        match &outcome.status {
            CodeStatus::Completed | CodeStatus::Failed { .. } => {}
            CodeStatus::LimitExceeded(limit) => parts.push(self.limit_notice(*limit)),
            CodeStatus::Busy => {
                return ToolOutput::error(
                    "The sandbox is busy, so the code did not run. Try again later.",
                );
            }
        }
        for (label, stream) in [("stdout", &outcome.stdout), ("stderr", &outcome.stderr)] {
            if !stream.is_empty() {
                parts.push(self.section(label, stream));
            }
        }
        if let CodeStatus::Failed { traceback } = &outcome.status {
            parts.push(self.section("traceback", traceback));
        }
        match outcome.result {
            ScriptResult::Unset => {}
            ScriptResult::Json(value) => parts.push(self.section("result", &value.to_string())),
            ScriptResult::NotJson(why) => {
                parts.push(self.section("result", &format!("not returned, it is not JSON: {why}")))
            }
        }
        if parts.is_empty() {
            parts.push("(no output)".to_string());
        }
        let content = parts.join("\n\n");
        if completed {
            ToolOutput::success(content)
        } else {
            ToolOutput::error(content)
        }
    }

    fn limit_notice(&self, limit: CodeLimit) -> String {
        let limits = &self.limits;
        let (what, key, value, advice) = match limit {
            CodeLimit::Instructions => (
                "CPU",
                "code_max_instructions",
                limits.code_max_instructions,
                "Do less work in one run.",
            ),
            CodeLimit::ActiveTime => (
                "active time",
                "code_max_active_secs",
                limits.code_max_active_secs,
                "Do less work in one run.",
            ),
            CodeLimit::Memory => (
                "memory",
                "code_max_memory_mb",
                limits.code_max_memory_mb,
                "Process the data in smaller pieces.",
            ),
        };
        format!("The run was stopped at its {what} limit ({key} = {value}). {advice}")
    }

    /// `label:` and the text, cut to its last `code_max_output_chars`
    /// characters with a notice when longer.
    fn section(&self, label: &str, text: &str) -> String {
        let cap = self.limits.code_max_output_chars;
        let total = text.chars().count();
        if total <= cap {
            return format!("{label}:\n{}", text.trim_end());
        }
        let tail: String = text.chars().skip(total - cap).collect();
        format!(
            "[{label} truncated — showing last {cap} of {total} chars]\n{label}:\n{}",
            tail.trim_end()
        )
    }
}

#[async_trait]
impl ToolHandler for RunCodeHandler {
    fn name(&self) -> &str {
        RUN_CODE_TOOL
    }

    fn description(&self) -> &str {
        "Run Python 3 code in an isolated sandbox and return what it prints. The standard \
         library is available and top-level `await` works. Set a variable named `result` to \
         return it as JSON. The code cannot reach files, the network, processes or environment \
         variables, and nothing is kept between runs."
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "code": { "type": "string", "description": "Python source to run." }
            },
            "required": ["code"],
        })
    }

    async fn run(
        &self,
        params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let Some(code) = params.get("code").and_then(Value::as_str) else {
            return Ok(ToolOutput::error(
                "run-code: the 'code' parameter (a string of Python) is required.",
            ));
        };
        let request = CodeRequest::new(code).with_limits(CodeLimits::from(&self.limits));
        Ok(match self.sandbox.run(request, None).await {
            Ok(outcome) => self.report(outcome),
            Err(e) => {
                warn!(error = %e, "the code sandbox failed");
                ToolOutput::error(format!("run-code: the sandbox failed: {e:#}"))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use assistant_core::types::conversation::Interface;
    use assistant_core::{CodeLimit, CodeOutcome, CodeStatus, ScriptResult};
    use assistant_test_support::ScriptedCodeSandbox;
    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    fn ctx() -> ExecutionContext {
        ExecutionContext {
            conversation_id: Uuid::nil(),
            agent_id: "run-code-test".into(),
            turn: 0,
            interface: Interface::Scheduler,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        }
    }

    async fn call(sandbox: ScriptedCodeSandbox, limits: LimitsConfig) -> ToolOutput {
        RunCodeHandler::new(Arc::new(sandbox), &limits)
            .run(
                HashMap::from([("code".to_string(), json!("print(1)"))]),
                &ctx(),
            )
            .await
            .unwrap()
    }

    async fn report(outcome: CodeOutcome) -> ToolOutput {
        let sandbox = ScriptedCodeSandbox::new().with_outcome(outcome);
        call(sandbox, LimitsConfig::default()).await
    }

    #[tokio::test]
    async fn runs_the_code_under_the_configured_limits() {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
        let limits = LimitsConfig {
            code_max_instructions: 7,
            code_max_active_secs: 8,
            code_max_memory_mb: 9,
            ..LimitsConfig::default()
        };

        RunCodeHandler::new(sandbox.clone(), &limits)
            .run(
                HashMap::from([("code".to_string(), json!("print(1)"))]),
                &ctx(),
            )
            .await
            .unwrap();

        let requests = sandbox.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].code, "print(1)");
        assert_eq!(requests[0].limits.max_instructions, 7);
        assert_eq!(requests[0].limits.max_active_time.as_secs(), 8);
        assert_eq!(requests[0].limits.max_memory_bytes, 9 * 1024 * 1024);
    }

    #[tokio::test]
    async fn a_completed_run_reports_output_and_result() {
        let out = report(CodeOutcome {
            stdout: "45\n".into(),
            stderr: "careful\n".into(),
            result: ScriptResult::Json(json!({ "total": 45 })),
            ..CodeOutcome::default()
        })
        .await;

        assert!(out.success);
        assert_eq!(
            out.content,
            "stdout:\n45\n\nstderr:\ncareful\n\nresult:\n{\"total\":45}"
        );
    }

    #[tokio::test]
    async fn a_silent_run_says_it_had_no_output() {
        let out = report(CodeOutcome::default()).await;

        assert!(out.success);
        assert_eq!(out.content, "(no output)");
    }

    #[tokio::test]
    async fn an_exception_keeps_the_output_written_before_it() {
        let out = report(CodeOutcome {
            status: CodeStatus::Failed {
                traceback: "Traceback (most recent call last):\nValueError: bad".into(),
            },
            stdout: "step 1\n".into(),
            ..CodeOutcome::default()
        })
        .await;

        assert!(!out.success);
        assert_eq!(
            out.content,
            "stdout:\nstep 1\n\ntraceback:\nTraceback (most recent call last):\nValueError: bad"
        );
    }

    #[tokio::test]
    async fn a_result_that_is_not_json_is_reported_with_the_output() {
        let out = report(CodeOutcome {
            stdout: "kept\n".into(),
            result: ScriptResult::NotJson("set is not JSON serializable".into()),
            ..CodeOutcome::default()
        })
        .await;

        assert!(out.success);
        assert_eq!(
            out.content,
            "stdout:\nkept\n\nresult:\nnot returned, it is not JSON: set is not JSON serializable"
        );
    }

    #[tokio::test]
    async fn a_limit_is_named_by_its_setting() {
        for (limit, key) in [
            (
                CodeLimit::Instructions,
                "code_max_instructions = 50000000000",
            ),
            (CodeLimit::ActiveTime, "code_max_active_secs = 120"),
            (CodeLimit::Memory, "code_max_memory_mb = 128"),
        ] {
            let out = report(CodeOutcome {
                status: CodeStatus::LimitExceeded(limit),
                stdout: "partial\n".into(),
                ..CodeOutcome::default()
            })
            .await;

            assert!(!out.success, "{limit:?}");
            assert!(out.content.contains(key), "{limit:?}: {}", out.content);
            assert!(out.content.contains("partial"), "{}", out.content);
        }
    }

    #[tokio::test]
    async fn a_busy_sandbox_says_the_code_did_not_run() {
        let out = report(CodeOutcome {
            status: CodeStatus::Busy,
            ..CodeOutcome::default()
        })
        .await;

        assert!(!out.success);
        assert_eq!(
            out.content,
            "The sandbox is busy, so the code did not run. Try again later."
        );
    }

    #[tokio::test]
    async fn long_text_keeps_its_tail_and_says_what_was_dropped() {
        let limits = LimitsConfig {
            code_max_output_chars: 4,
            ..LimitsConfig::default()
        };
        let long = "abcdefäöü".to_string();
        let sandbox = ScriptedCodeSandbox::new().with_outcome(CodeOutcome {
            status: CodeStatus::Failed {
                traceback: long.clone(),
            },
            stdout: long.clone(),
            stderr: long.clone(),
            result: ScriptResult::Json(json!(long)),
        });

        let out = call(sandbox, limits).await;

        for label in ["stdout", "stderr", "traceback"] {
            let shown = format!("[{label} truncated — showing last 4 of 9 chars]\n{label}:\nfäöü");
            assert!(out.content.contains(&shown), "{label}: {}", out.content);
        }
        let result = "[result truncated — showing last 4 of 11 chars]\nresult:\näöü\"";
        assert!(out.content.contains(result), "{}", out.content);
        assert!(!out.content.contains("abc"), "{}", out.content);
    }

    #[tokio::test]
    async fn a_missing_code_parameter_is_named_and_nothing_runs() {
        for params in [
            HashMap::new(),
            HashMap::from([("code".to_string(), json!(1))]),
        ] {
            let sandbox = Arc::new(ScriptedCodeSandbox::new());

            let out = RunCodeHandler::new(sandbox.clone(), &LimitsConfig::default())
                .run(params, &ctx())
                .await
                .unwrap();

            assert!(!out.success);
            assert!(out.content.contains("'code'"), "{}", out.content);
            assert!(sandbox.requests().is_empty());
        }
    }

    #[tokio::test]
    async fn a_sandbox_failure_is_a_tool_error() {
        let sandbox = ScriptedCodeSandbox::new().with_failure("runtime did not load");

        let out = call(sandbox, LimitsConfig::default()).await;

        assert!(!out.success);
        assert!(
            out.content.contains("runtime did not load"),
            "{}",
            out.content
        );
    }
}
