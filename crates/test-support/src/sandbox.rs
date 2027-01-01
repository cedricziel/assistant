//! [`ScriptedCodeSandbox`]: a [`CodeSandbox`] that runs nothing.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Result, anyhow};
use assistant_core::{CodeOutcome, CodeRequest, CodeSandbox};
use async_trait::async_trait;

#[derive(Default)]
struct Script {
    replies: VecDeque<Result<CodeOutcome>>,
    requests: Vec<CodeRequest>,
}

/// Answers each run with the next scripted reply and records the request.
/// A run with nothing left to reply fails.
#[derive(Default)]
pub struct ScriptedCodeSandbox {
    script: Mutex<Script>,
}

impl ScriptedCodeSandbox {
    pub fn new() -> Self {
        Self::default()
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

    fn script(&self) -> MutexGuard<'_, Script> {
        self.script.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl CodeSandbox for ScriptedCodeSandbox {
    async fn run(&self, request: CodeRequest) -> Result<CodeOutcome> {
        let mut script = self.script();
        script.requests.push(request);
        script
            .replies
            .pop_front()
            .unwrap_or_else(|| Err(anyhow!("no scripted outcome left")))
    }
}
