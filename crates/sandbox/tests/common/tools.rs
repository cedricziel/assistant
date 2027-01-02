//! A scripted [`NestedToolCaller`].

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use assistant_core::llm::tool_spec::ToolSpec;
use assistant_core::nested_tools::{
    ApprovalWaits, NestedTool, NestedToolCaller, NestedToolError, code_names,
};
use assistant_core::{CodeOutcome, CodeRequest, CodeSandbox};
use assistant_sandbox::EryxSandbox;
use async_trait::async_trait;
use serde_json::{Map, Value, json};
use tokio::sync::{Barrier, watch};

/// What a tool of [`FakeTools`] does when called.
#[derive(Clone)]
pub enum Behaviour {
    /// Return the arguments it was given.
    Echo,
    Return(Value),
    Fail(NestedToolError),
    /// Never return.
    Hang,
    /// Wait until this many calls are waiting, then never return.
    HangAfter(Arc<Barrier>),
    /// Return once this many calls are waiting.
    Meet(Arc<Barrier>),
    /// Wait this long for a person to approve the call, then echo.
    Approve(Duration),
    /// Wait for a person who never answers.
    AskForever,
    /// Wait for a person, who answers once this many calls are waiting.
    AskTogether(Arc<Barrier>),
}

#[derive(Default)]
pub struct Calls {
    /// Every call made, as `(tool name, arguments)`.
    pub made: Mutex<Vec<(String, Map<String, Value>)>>,
    running: AtomicUsize,
    /// The most calls that were running at once.
    pub most_running: AtomicUsize,
    /// Calls whose future was dropped before it finished.
    pub dropped: AtomicUsize,
}

impl Calls {
    pub fn count(&self) -> usize {
        self.made
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    pub fn running(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }
}

pub struct FakeTools {
    tools: Vec<(String, Behaviour)>,
    /// The description of each tool, also found in its schema.
    description: String,
    /// The parameter schema of each tool, when not the default.
    schema: Option<Value>,
    pub calls: Arc<Calls>,
    pub waits: ApprovalWaits,
}

impl FakeTools {
    /// Tools by tool name, such as `file-read`.
    pub fn new<const N: usize>(tools: [(&str, Behaviour); N]) -> Arc<Self> {
        Self::described("A tool.", tools)
    }

    pub fn described<const N: usize>(
        description: &str,
        tools: [(&str, Behaviour); N],
    ) -> Arc<Self> {
        Arc::new(Self {
            schema: None,
            description: description.to_owned(),
            tools: tools.map(|(name, what)| (name.to_owned(), what)).into(),
            calls: Arc::default(),
            waits: ApprovalWaits::default(),
        })
    }
}

impl FakeTools {
    /// Tools that all take the parameters `properties` describes.
    pub fn typed<const N: usize>(properties: Value, tools: [(&str, Behaviour); N]) -> Arc<Self> {
        let mut typed = Self::new(tools);
        let schema = json!({ "type": "object", "properties": properties });
        if let Some(typed) = Arc::get_mut(&mut typed) {
            typed.schema = Some(schema);
        }
        typed
    }
}

/// Counts a call as running until it is dropped.
struct Running<'a> {
    calls: &'a Calls,
    finished: bool,
}

impl<'a> Running<'a> {
    fn new(calls: &'a Calls) -> Self {
        let running = calls.running.fetch_add(1, Ordering::SeqCst) + 1;
        calls.most_running.fetch_max(running, Ordering::SeqCst);
        Self {
            calls,
            finished: false,
        }
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.calls.running.fetch_sub(1, Ordering::SeqCst);
        if !self.finished {
            self.calls.dropped.fetch_add(1, Ordering::SeqCst);
        }
    }
}

#[async_trait]
impl NestedToolCaller for FakeTools {
    fn tools(&self) -> Vec<NestedTool> {
        code_names(self.tools.iter().map(|(name, _)| name.as_str()))
            .into_iter()
            .map(|(code_name, name)| NestedTool {
                code_name,
                spec: ToolSpec {
                    name: name.to_owned(),
                    description: self.description.clone(),
                    params_schema: self
                        .schema
                        .clone()
                        .unwrap_or_else(|| json!({ "type": "object", "title": self.description })),
                    is_mutating: false,
                    requires_confirmation: false,
                    requires_rich_client: false,
                },
            })
            .collect()
    }

    fn approval_waits(&self) -> watch::Receiver<usize> {
        self.waits.subscribe()
    }

    async fn call(
        &self,
        code_name: &str,
        params: Map<String, Value>,
    ) -> Result<Value, NestedToolError> {
        let names = code_names(self.tools.iter().map(|(name, _)| name.as_str()));
        let tool = names
            .get(code_name)
            .and_then(|name| self.tools.iter().find(|(tool, _)| tool == name));
        let Some((name, behaviour)) = tool else {
            return Err(NestedToolError::Unknown(code_name.to_owned()));
        };
        self.calls
            .made
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((name.clone(), params.clone()));
        let mut running = Running::new(&self.calls);
        let result = match behaviour {
            Behaviour::Echo => Ok(Value::Object(params)),
            Behaviour::Return(value) => Ok(value.clone()),
            Behaviour::Fail(error) => Err(error.clone()),
            Behaviour::Hang => std::future::pending().await,
            Behaviour::HangAfter(barrier) => {
                barrier.wait().await;
                std::future::pending().await
            }
            Behaviour::Meet(barrier) => {
                barrier.wait().await;
                Ok(Value::Object(params))
            }
            Behaviour::Approve(after) => {
                let waiting = self.waits.enter();
                tokio::time::sleep(*after).await;
                drop(waiting);
                Ok(Value::Object(params))
            }
            Behaviour::AskTogether(barrier) => {
                let _waiting = self.waits.enter();
                barrier.wait().await;
                Ok(Value::Object(params))
            }
            Behaviour::AskForever => {
                let _waiting = self.waits.enter();
                std::future::pending().await
            }
        };
        running.finished = true;
        result
    }
}

/// Run `code` with `tools` callable from it.
pub async fn run_with_tools(
    sandbox: &EryxSandbox,
    code: &str,
    tools: Arc<FakeTools>,
) -> CodeOutcome {
    let run = sandbox.run(CodeRequest::new(code), Some(tools));
    tokio::time::timeout(Duration::from_secs(60), run)
        .await
        .expect("the run ends")
        .expect("the sandbox itself works")
}
