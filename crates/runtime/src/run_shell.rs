//! The `run-shell` tool: a shell script the LLM wrote, run in a
//! [`CodeSandbox`].

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use serde_json::{Value, json};
use tracing::warn;

use assistant_core::types::conversation::ExecutionContext;
use assistant_core::types::permissions::LimitsConfig;
use assistant_core::{
    CodeLanguage, CodeLimits, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, SHELL_COMMANDS,
    ToolHandler, ToolOutput,
};
use assistant_tool_executor::ToolExecutor;

use crate::interaction::ToolCallScope;
use crate::run_code::with_names;

pub(crate) const RUN_SHELL_TOOL: &str = "run-shell";

/// The shell's status for a command it does not find.
const NOT_FOUND: i32 = 127;

/// What the model reads. Some providers refuse one over 1024 characters, so it
/// is short enough to leave room for the names of tools.
fn description() -> String {
    format!(
        "Run a bash-compatible script in a sandbox; returns exit code, stdout and stderr. For \
         text and data work. Besides shell built-ins only these commands exist: {}. No host \
         programs, network or server files (use `bash`). /data and /tmp are in memory, empty at \
         each run.",
        SHELL_COMMANDS.join(", ")
    )
}

/// [`description`] for a turn whose scripts may call `names`, the code names of
/// tools, in the order to list them.
pub(crate) fn description_for(names: &[&str]) -> String {
    if names.is_empty() {
        return description();
    }
    let text = format!(
        "{} Tools are commands, `tools.<name> --param value` (or `--json`), checked like direct \
         calls; exit 126 if refused, 1 if it fails: ",
        description()
    );
    with_names(&text, names)
}

/// Offer `run-shell` on `executor` when `sandbox` has a shell.
pub fn register_run_shell(
    executor: &ToolExecutor,
    sandbox: Option<Arc<dyn CodeSandbox>>,
    limits: &LimitsConfig,
) {
    if let Some(sandbox) = sandbox.filter(|sandbox| sandbox.supports(CodeLanguage::Shell)) {
        executor.register_ambient_tool(Arc::new(RunShellHandler::new(sandbox, limits)));
    }
}

/// Runs the LLM's shell script in a [`CodeSandbox`] under the organization's
/// limits.
pub struct RunShellHandler {
    sandbox: Arc<dyn CodeSandbox>,
    limits: LimitsConfig,
    description: String,
}

impl RunShellHandler {
    pub fn new(sandbox: Arc<dyn CodeSandbox>, limits: &LimitsConfig) -> Self {
        Self {
            sandbox,
            limits: limits.clone(),
            description: description(),
        }
    }

    /// The outcome as text the LLM can act on.
    fn report(&self, outcome: CodeOutcome) -> ToolOutput {
        let mut parts = Vec::new();
        let exit_code = match &outcome.status {
            CodeStatus::Completed => Some(0),
            CodeStatus::Exited { code } => Some(*code),
            CodeStatus::Failed { traceback } => {
                parts.push(traceback.clone());
                None
            }
            CodeStatus::LimitExceeded(limit) => {
                parts.push(self.limits.shell_limit_notice(*limit));
                None
            }
            CodeStatus::Busy => {
                return ToolOutput::error(
                    "The sandbox is busy, so the script did not run. Try again later.",
                );
            }
        };
        if let Some(code) = exit_code {
            parts.push(format!("exit code: {code}"));
        }
        for (label, stream) in [("stdout", &outcome.stdout), ("stderr", &outcome.stderr)] {
            if !stream.is_empty() {
                parts.push(self.limits.code_output_section(label, stream));
            }
        }
        if exit_code == Some(NOT_FOUND) {
            parts.push(format!(
                "Exit code {NOT_FOUND}: a command is not available in the sandbox. Only the \
                 shell's built-ins and these exist: {}. Host programs need the `bash` tool.",
                SHELL_COMMANDS.join(", ")
            ));
        }
        let content = parts.join("\n\n");
        if exit_code == Some(0) {
            ToolOutput::success(content)
        } else {
            ToolOutput::error(content)
        }
    }
}

#[async_trait]
impl ToolHandler for RunShellHandler {
    fn name(&self) -> &str {
        RUN_SHELL_TOOL
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "Shell script to run." }
            },
            "required": ["command"],
        })
    }

    async fn run(
        &self,
        params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let Some(script) = params.get("command").and_then(Value::as_str) else {
            return Ok(ToolOutput::error(
                "run-shell: the 'command' parameter (a shell script, as a string) is required.",
            ));
        };
        let request = CodeRequest::shell(script).with_limits(CodeLimits::from(&self.limits));
        // Read here, before the run: the scope does not follow the sandbox to
        // its tasks.
        let tools = ToolCallScope::current().and_then(|scope| scope.nested_tools);
        Ok(match self.sandbox.run(request, tools).await {
            Ok(outcome) => self.report(outcome),
            Err(e) => {
                warn!(error = %e, "the code sandbox failed");
                ToolOutput::error(format!("run-shell: the sandbox failed: {e:#}"))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use assistant_core::types::conversation::{ExecutionContext, Interface};
    use assistant_core::types::permissions::LimitsConfig;
    use assistant_core::{
        CodeLanguage, CodeLimit, CodeOutcome, CodeStatus, SHELL_COMMANDS, ToolHandler, ToolOutput,
    };
    use assistant_test_support::ScriptedCodeSandbox;
    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    fn ctx() -> ExecutionContext {
        ExecutionContext {
            conversation_id: Uuid::nil(),
            agent_id: "run-shell-test".into(),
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

    fn command(script: &str) -> HashMap<String, serde_json::Value> {
        HashMap::from([("command".to_string(), json!(script))])
    }

    async fn report(outcome: CodeOutcome) -> ToolOutput {
        let sandbox = ScriptedCodeSandbox::new().with_outcome(outcome);
        RunShellHandler::new(Arc::new(sandbox), &LimitsConfig::default())
            .run(command("true"), &ctx())
            .await
            .unwrap()
    }

    fn handler() -> RunShellHandler {
        RunShellHandler::new(
            Arc::new(ScriptedCodeSandbox::new()),
            &LimitsConfig::default(),
        )
    }

    #[test]
    fn the_description_names_every_command_and_points_to_bash() {
        let handler = handler();

        let description = handler.description();

        for name in SHELL_COMMANDS {
            let listed = description
                .split([' ', ',', '.', ':', '(', ')'])
                .any(|word| word == *name);
            assert!(listed, "{name}: {description}");
        }
        assert!(description.contains("`bash`"), "{description}");
        assert!(description.chars().count() <= 1024, "{description}");
    }

    #[tokio::test]
    async fn runs_the_script_as_shell_under_the_configured_limits() {
        let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
        let limits = LimitsConfig {
            code_max_memory_mb: 9,
            shell_max_command_memory_mb: 7,
            ..LimitsConfig::default()
        };

        RunShellHandler::new(sandbox.clone(), &limits)
            .run(command("echo 1"), &ctx())
            .await
            .unwrap();

        let requests = sandbox.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].code, "echo 1");
        assert_eq!(requests[0].language, CodeLanguage::Shell);
        assert_eq!(requests[0].limits.max_memory_bytes, 9 * 1024 * 1024);
        assert_eq!(requests[0].limits.max_command_memory_bytes, 7 * 1024 * 1024);
    }

    #[tokio::test]
    async fn a_successful_run_reports_the_exit_code_and_both_streams() {
        let out = report(CodeOutcome {
            stdout: "45\n".into(),
            stderr: "careful\n".into(),
            ..CodeOutcome::default()
        })
        .await;

        assert!(out.success);
        assert_eq!(
            out.content,
            "exit code: 0\n\nstdout:\n45\n\nstderr:\ncareful"
        );
    }

    #[tokio::test]
    async fn a_non_zero_exit_is_an_error_with_the_output() {
        let out = report(CodeOutcome {
            status: CodeStatus::Exited { code: 3 },
            stdout: "step 1\n".into(),
            ..CodeOutcome::default()
        })
        .await;

        assert!(!out.success);
        assert_eq!(out.content, "exit code: 3\n\nstdout:\nstep 1");
    }

    #[tokio::test]
    async fn an_unknown_command_says_what_there_is_and_points_to_bash() {
        let out = report(CodeOutcome {
            status: CodeStatus::Exited { code: 127 },
            stderr: "error: command not found: cargo\n".into(),
            ..CodeOutcome::default()
        })
        .await;

        assert!(!out.success);
        assert!(out.content.contains("cargo"), "{}", out.content);
        assert!(out.content.contains("not available"), "{}", out.content);
        assert!(out.content.contains("`bash`"), "{}", out.content);
        assert!(out.content.contains(" jq"), "{}", out.content);
    }

    #[tokio::test]
    async fn a_run_out_of_memory_says_so_and_keeps_its_output() {
        let out = report(CodeOutcome {
            status: CodeStatus::LimitExceeded(CodeLimit::Memory),
            stdout: "partial\n".into(),
            ..CodeOutcome::default()
        })
        .await;

        assert!(!out.success);
        assert!(
            out.content.contains("shell_max_command_memory_mb = 128"),
            "{}",
            out.content
        );
        assert!(out.content.contains("partial"), "{}", out.content);
    }

    #[tokio::test]
    async fn a_script_that_takes_the_shell_down_is_an_error() {
        let out = report(CodeOutcome {
            status: CodeStatus::Failed {
                traceback: "The interpreter stopped".into(),
            },
            ..CodeOutcome::default()
        })
        .await;

        assert!(!out.success);
        assert!(
            out.content.contains("The interpreter stopped"),
            "{}",
            out.content
        );
    }

    #[tokio::test]
    async fn a_busy_sandbox_says_the_script_did_not_run() {
        let out = report(CodeOutcome {
            status: CodeStatus::Busy,
            ..CodeOutcome::default()
        })
        .await;

        assert!(!out.success);
        assert!(out.content.contains("did not run"), "{}", out.content);
    }

    #[tokio::test]
    async fn a_missing_command_parameter_is_named_and_nothing_runs() {
        let sandbox = Arc::new(ScriptedCodeSandbox::new());

        let out = RunShellHandler::new(sandbox.clone(), &LimitsConfig::default())
            .run(HashMap::new(), &ctx())
            .await
            .unwrap();

        assert!(!out.success);
        assert!(out.content.contains("'command'"), "{}", out.content);
        assert!(sandbox.requests().is_empty());
    }
}
