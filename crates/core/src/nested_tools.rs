//! Tool calls made from inside a running tool, such as sandboxed code.
//!
//! The runtime implements [`NestedToolCaller`] for one outer tool call, over
//! the same permission gate a direct call passes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Map, Value};
use tokio::sync::watch;
use tracing::warn;

use crate::llm::tool_spec::ToolSpec;

/// The tools the current turn's code may call, and how to call them.
///
/// Owned and `Send + Sync`, so calls can come from any task.
#[async_trait]
pub trait NestedToolCaller: Send + Sync {
    /// The callable tools, sorted by code name.
    fn tools(&self) -> Vec<NestedTool>;

    /// The number of calls waiting for a person to approve them, those queued
    /// behind another approval included. A call stops counting before its tool
    /// runs, and so before [`call`](Self::call) returns. A call that is dropped
    /// has stopped counting once the drop returns.
    ///
    /// Whoever runs the code watches this to stop its time limit, and to give
    /// up its run slot, while a person is what it waits for.
    fn approval_waits(&self) -> watch::Receiver<usize>;

    /// Run the tool called `code_name` if the turn may. Returns the tool's
    /// structured data when an MCP tool provides it, and otherwise its text.
    async fn call(
        &self,
        code_name: &str,
        params: Map<String, Value>,
    ) -> Result<Value, NestedToolError>;
}

/// A [`NestedToolCaller`] opened for code that no turn runs, such as a
/// workflow step's. Dropping it ends its calls, as [`finish`](Self::finish)
/// does.
pub trait NestedSession: Send {
    fn caller(&self) -> Arc<dyn NestedToolCaller>;

    /// End the calls in flight, refuse later ones and say what was called.
    fn finish(self: Box<Self>) -> NestedSummary;
}

/// What the calls of a [`NestedSession`] left. No arguments and no results.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NestedSummary {
    pub calls: Vec<NestedCall>,
    /// Files the calls attached, which a session has nowhere to put.
    pub discarded_files: usize,
}

/// One nested call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestedCall {
    pub tool: String,
    /// `ok`, `error`, `denied` or `cancelled`.
    pub status: &'static str,
    /// How long the tool ran.
    pub duration: Duration,
}

/// The count behind [`NestedToolCaller::approval_waits`].
#[derive(Debug, Clone, Default)]
pub struct ApprovalWaits(watch::Sender<usize>);

impl ApprovalWaits {
    pub fn subscribe(&self) -> watch::Receiver<usize> {
        self.0.subscribe()
    }

    /// Count one waiting call until the guard is dropped.
    pub fn enter(&self) -> ApprovalWait {
        self.0.send_modify(|waiting| *waiting += 1);
        ApprovalWait(self.0.clone())
    }
}

/// One call counted by [`ApprovalWaits`].
#[derive(Debug)]
pub struct ApprovalWait(watch::Sender<usize>);

impl Drop for ApprovalWait {
    fn drop(&mut self) {
        self.0.send_modify(|waiting| *waiting -= 1);
    }
}

/// One callable tool and the name code calls it by.
#[derive(Debug, Clone)]
pub struct NestedTool {
    pub code_name: String,
    pub spec: ToolSpec,
}

/// Why a nested call produced no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NestedToolError {
    /// The permission gate or the user refused the call; the tool did not run.
    Denied(String),
    /// The tool ran, or was meant to, and reported an error.
    Failed(String),
    /// The run used up its nested calls; the tool did not run.
    CallLimit(usize),
    /// No callable tool has this name.
    Unknown(String),
}

impl fmt::Display for NestedToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied(reason) | Self::Failed(reason) => f.write_str(reason),
            Self::CallLimit(limit) => {
                write!(f, "the limit of {limit} tool calls per run is reached")
            }
            Self::Unknown(name) => write!(f, "no tool named '{name}' is callable from code"),
        }
    }
}

impl std::error::Error for NestedToolError {}

/// Map each tool to the Python name code calls it by, as `code name -> tool
/// name`. Tools whose names collide are all left out, with a warning.
pub fn code_names<'a>(tool_names: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, &'a str> {
    let mut by_code_name: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for name in tool_names {
        by_code_name
            .entry(code_name(name))
            .or_default()
            .insert(name);
    }
    by_code_name
        .into_iter()
        .filter_map(|(code_name, names)| {
            if names.len() > 1 {
                warn!(
                    %code_name,
                    tools = ?names,
                    "tools share one code name; none of them is callable from code"
                );
                return None;
            }
            names.first().map(|name| (code_name, *name))
        })
        .collect()
}

/// `tool_name` with everything but ASCII letters, digits and `_` replaced by
/// `_`, as is a leading digit.
fn code_name(tool_name: &str) -> String {
    tool_name
        .chars()
        .enumerate()
        .map(|(i, c)| match c {
            'a'..='z' | 'A'..='Z' | '_' => c,
            '0'..='9' if i > 0 => c,
            _ => '_',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::sync::Semaphore;

    use super::*;

    fn pairs<'a>(names: &[&'a str]) -> Vec<(String, &'a str)> {
        code_names(names.iter().copied()).into_iter().collect()
    }

    #[test]
    fn characters_python_rejects_become_underscores() {
        assert_eq!(
            pairs(&["file-read", "mcp__home.lab__get state"]),
            [
                ("file_read".to_owned(), "file-read"),
                (
                    "mcp__home_lab__get_state".to_owned(),
                    "mcp__home.lab__get state"
                ),
            ]
        );
    }

    #[test]
    fn a_leading_digit_and_non_ascii_letters_are_replaced() {
        assert_eq!(
            pairs(&["1up", "caf\u{e9}"]),
            [("_up".to_owned(), "1up"), ("caf_".to_owned(), "caf\u{e9}"),]
        );
    }

    #[test]
    fn colliding_names_are_all_left_out() {
        assert_eq!(pairs(&["a-b", "a_b", "a.b", "c"]), [("c".to_owned(), "c")]);
    }

    #[test]
    fn one_name_listed_twice_is_not_a_collision() {
        assert_eq!(pairs(&["a-b", "a-b"]), [("a_b".to_owned(), "a-b")]);
    }

    /// A caller whose every call waits for a person until one is let through.
    struct Waiting {
        waits: ApprovalWaits,
        answers: Semaphore,
    }

    #[async_trait]
    impl NestedToolCaller for Waiting {
        fn tools(&self) -> Vec<NestedTool> {
            Vec::new()
        }

        fn approval_waits(&self) -> watch::Receiver<usize> {
            self.waits.subscribe()
        }

        async fn call(&self, _: &str, _: Map<String, Value>) -> Result<Value, NestedToolError> {
            let _waiting = self.waits.enter();
            if let Ok(answer) = self.answers.acquire().await {
                answer.forget();
            }
            Ok(Value::Null)
        }
    }

    #[tokio::test]
    async fn whoever_runs_the_code_sees_calls_start_and_stop_waiting() {
        let caller = Arc::new(Waiting {
            waits: ApprovalWaits::default(),
            answers: Semaphore::new(0),
        });
        let mut waiting = caller.approval_waits();
        assert_eq!(*waiting.borrow(), 0);
        let call = |caller: Arc<Waiting>| async move { caller.call("a", Map::new()).await };
        let first = tokio::spawn(call(caller.clone()));
        let second = tokio::spawn(call(caller.clone()));

        waiting.wait_for(|n| *n == 2).await.unwrap();
        caller.answers.add_permits(1);
        waiting.wait_for(|n| *n == 1).await.unwrap();
        // A call given up on stops waiting too.
        first.abort();
        second.abort();
        waiting.wait_for(|n| *n == 0).await.unwrap();
    }
}
