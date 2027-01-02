//! Running code the LLM wrote, without giving it access to the host.
//!
//! [`CodeSandbox`] is the only seam to the engine: its types carry nothing of
//! the engine's, so the engine can be replaced.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;

use crate::nested_tools::NestedToolCaller;

/// Runs code in isolation from the host and from every other run.
#[async_trait]
pub trait CodeSandbox: Send + Sync {
    /// Run the code of one request. Dropping the future stops the run.
    ///
    /// The code reaches the tools of `tools` as `await tools.<code name>(...)`
    /// and no others; without a caller it has none. No call outlives the run:
    /// the future of [`NestedToolCaller::call`] is dropped when the run ends.
    ///
    /// A script that fails, hits a limit or finds no free slot is a
    /// [`CodeOutcome`]. `Err` means the sandbox itself failed.
    async fn run(
        &self,
        request: CodeRequest,
        tools: Option<Arc<dyn NestedToolCaller>>,
    ) -> Result<CodeOutcome>;

    /// Whether [`run`](Self::run) takes requests in `language`.
    fn supports(&self, language: CodeLanguage) -> bool {
        language == CodeLanguage::Python
    }
}

/// What the code of a request is written in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CodeLanguage {
    /// Python. Top-level `await` is allowed.
    #[default]
    Python,
    /// A bash-compatible script that runs only the commands shipped with the
    /// sandbox, and the run's tools as `tools.<name>` commands.
    Shell,
}

/// One run: the code and what it may use.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CodeRequest {
    pub code: String,
    pub language: CodeLanguage,
    pub limits: CodeLimits,
}

impl CodeRequest {
    /// A Python script.
    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            language: CodeLanguage::Python,
            limits: CodeLimits::default(),
        }
    }

    /// A shell script.
    pub fn shell(script: impl Into<String>) -> Self {
        Self {
            language: CodeLanguage::Shell,
            ..Self::new(script)
        }
    }

    pub fn with_limits(mut self, limits: CodeLimits) -> Self {
        self.limits = limits;
        self
    }
}

/// The commands a shell script can run besides the shell's built-ins, by name.
pub const SHELL_COMMANDS: &[&str] = &[
    "awk",
    "b2sum",
    "base64",
    "basename",
    "cat",
    "cmp",
    "comm",
    "cp",
    "cut",
    "date",
    "diff",
    "dirname",
    "find",
    "grep",
    "head",
    "jq",
    "ls",
    "md5sum",
    "mkdir",
    "mv",
    "paste",
    "printenv",
    "readlink",
    "realpath",
    "rm",
    "rmdir",
    "sed",
    "seq",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "sleep",
    "sort",
    "tail",
    "tee",
    "touch",
    "tr",
    "uniq",
    "wc",
    "xargs",
];

/// What a run may use before it is stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodeLimits {
    /// CPU work, counted in WebAssembly instructions.
    pub max_instructions: u64,
    /// Wall-clock time the run is executing. Waiting for a slot, or only for a
    /// person to approve its calls, does not count.
    pub max_active_time: Duration,
    /// Wall-clock time from the start of the run to its end, waits included.
    pub max_total_time: Duration,
    /// Memory of the interpreter.
    pub max_memory_bytes: u64,
    /// Memory of the commands a shell script starts, together.
    pub max_command_memory_bytes: u64,
    /// Calls the script may make to the host for tools, counting the ones that
    /// are refused or cancelled. One more stops the run.
    pub max_tool_requests: usize,
}

impl Default for CodeLimits {
    fn default() -> Self {
        Self {
            max_instructions: 50_000_000_000,
            max_active_time: Duration::from_secs(120),
            max_total_time: Duration::from_secs(1_800),
            max_memory_bytes: 128 * 1024 * 1024,
            max_command_memory_bytes: 128 * 1024 * 1024,
            max_tool_requests: 1_000,
        }
    }
}

/// The limit a run reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeLimit {
    Instructions,
    ActiveTime,
    Memory,
    ToolRequests,
    TotalTime,
}

/// How a run ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CodeStatus {
    /// The script ran to its end.
    #[default]
    Completed,
    /// The script raised, or did not compile.
    Failed { traceback: String },
    /// A shell script ended with a status other than zero.
    Exited { code: i32 },
    /// The run was stopped at a limit.
    LimitExceeded(CodeLimit),
    /// No slot came free, so the code never started.
    Busy,
}

/// The script's `result` variable.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum ScriptResult {
    #[default]
    Unset,
    Json(serde_json::Value),
    /// Set to a value that cannot be serialised as JSON; says why.
    NotJson(String),
}

/// What one run produced. Output written before a failure is kept; a run the
/// engine had to stop leaves none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CodeOutcome {
    pub status: CodeStatus,
    pub stdout: String,
    pub stderr: String,
    pub result: ScriptResult,
}
