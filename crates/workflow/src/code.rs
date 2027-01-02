//! The `code` action: a workflow step's Python, run in a [`CodeSandbox`].

use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};
use tracing::warn;

use assistant_core::types::permissions::LimitsConfig;
use assistant_core::{CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult};

use crate::action::{WorkflowActionExecutor, WorkflowActionInput, WorkflowActionResult};

/// Executes `code` action nodes.
pub struct CodeActionExecutor {
    sandbox: Option<Arc<dyn CodeSandbox>>,
    limits: LimitsConfig,
}

impl CodeActionExecutor {
    /// Without a `sandbox` every code step fails and says why.
    pub fn new(sandbox: Option<Arc<dyn CodeSandbox>>, limits: &LimitsConfig) -> Self {
        Self {
            sandbox,
            limits: limits.clone(),
        }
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
        let Some(sandbox) = &self.sandbox else {
            return Ok(WorkflowActionResult::failure(
                "The sandbox is unavailable on this server, so the code did not run.",
            ));
        };
        let source = script(code, &input.trigger_payload, &input.step_outputs);
        let request = CodeRequest::new(source).with_limits(CodeLimits::from(&self.limits));
        Ok(match sandbox.run(request).await {
            Ok(outcome) => self.report(outcome),
            Err(e) => {
                warn!(run_id = %input.run_id, node_id = %input.node_id, error = %e,
                    "the code sandbox failed");
                WorkflowActionResult::failure(format!("The sandbox failed: {e:#}"))
            }
        })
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
    use base64::engine::general_purpose::STANDARD;
    use serde_json::{Value, json};
    use uuid::Uuid;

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

    /// Run `print(1)` against a sandbox that answers with `outcome`.
    async fn execute(outcome: CodeOutcome, limits: LimitsConfig) -> WorkflowActionResult {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(outcome));
        CodeActionExecutor::new(Some(sandbox), &limits)
            .execute(input("print(1)", json!({}), json!({})))
            .await
            .unwrap()
    }

    /// The request the sandbox got for a step with this code and data.
    async fn request_for(code: &str, trigger: Value, steps: Value) -> CodeRequest {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
        CodeActionExecutor::new(Some(sandbox.clone()), &LimitsConfig::default())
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

        CodeActionExecutor::new(Some(sandbox.clone()), &limits)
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
        let result = CodeActionExecutor::new(None, &LimitsConfig::default())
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

        let result = CodeActionExecutor::new(Some(sandbox), &LimitsConfig::default())
            .execute(input("result = 1", json!({}), json!({})))
            .await
            .unwrap();

        assert_failed(&result, "The sandbox failed: engine crashed");
    }
}
