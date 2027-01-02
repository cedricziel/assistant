//! [`ScriptedCodeSandbox`]: a [`CodeSandbox`] that runs nothing.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Result, anyhow};
use assistant_core::nested_tools::NestedToolCaller;
use assistant_core::{CodeLanguage, CodeOutcome, CodeRequest, CodeSandbox};
use async_trait::async_trait;

#[derive(Default)]
struct Script {
    replies: VecDeque<Result<CodeOutcome>>,
    requests: Vec<CodeRequest>,
    tool_callers: Vec<Option<Arc<dyn NestedToolCaller>>>,
}

/// Answers each run with the next scripted reply and records the request.
/// A run with nothing left to reply fails.
#[derive(Default)]
pub struct ScriptedCodeSandbox {
    script: Mutex<Script>,
    shell: bool,
}

impl ScriptedCodeSandbox {
    pub fn new() -> Self {
        Self::default()
    }

    /// Say that shell scripts run too.
    pub fn with_shell(mut self) -> Self {
        self.shell = true;
        self
    }

    /// Queue an outcome.
    pub fn with_outcome(self, outcome: CodeOutcome) -> Self {
        self.script().replies.push_back(Ok(outcome));
        self
    }

    /// Queue a failure of the sandbox itself.
    pub fn with_failure(self, message: impl Into<String>) -> Self {
        let error = anyhow!(message.into());
        self.script().replies.push_back(Err(error));
        self
    }

    /// Every request run so far, oldest first.
    pub fn requests(&self) -> Vec<CodeRequest> {
        self.script().requests.clone()
    }

    /// The tool caller of every run so far, oldest first.
    pub fn tool_callers(&self) -> Vec<Option<Arc<dyn NestedToolCaller>>> {
        self.script().tool_callers.clone()
    }

    fn script(&self) -> MutexGuard<'_, Script> {
        self.script.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl CodeSandbox for ScriptedCodeSandbox {
    fn supports(&self, language: CodeLanguage) -> bool {
        language == CodeLanguage::Python || self.shell
    }

    async fn run(
        &self,
        request: CodeRequest,
        tools: Option<Arc<dyn NestedToolCaller>>,
    ) -> Result<CodeOutcome> {
        let mut script = self.script();
        script.requests.push(request);
        script.tool_callers.push(tools);
        script
            .replies
            .pop_front()
            .unwrap_or_else(|| Err(anyhow!("no scripted outcome left")))
    }
}
