//! Tool calls made from inside a running tool, such as sandboxed code.
//!
//! The runtime implements [`NestedToolCaller`] for one outer tool call, over
//! the same permission gate a direct call passes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use async_trait::async_trait;
use serde_json::{Map, Value};
use tracing::warn;

use crate::llm::tool_spec::ToolSpec;

/// The tools the current turn's code may call, and how to call them.
///
/// Owned and `Send + Sync`, so calls can come from any task.
#[async_trait]
pub trait NestedToolCaller: Send + Sync {
    /// The callable tools, sorted by code name.
    fn tools(&self) -> Vec<NestedTool>;

    /// Run the tool called `code_name` if the turn may. Returns the tool's
    /// structured data when an MCP tool provides it, and otherwise its text.
    async fn call(
        &self,
        code_name: &str,
        params: Map<String, Value>,
    ) -> Result<Value, NestedToolError>;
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
}
