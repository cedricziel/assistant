//! Finding MCP tools on demand: what the model sees of them without their
//! schemas.
//!
//! [`render_list`] names the tools in the system prompt, and a [`ToolIndex`]
//! ranks them against keyword queries. Tool
//! names, server names and descriptions come from external
//! servers, so treat them as untrusted text.

mod list;
mod ranking;

pub use list::render_list;
pub use ranking::{MAX_MATCHES, SearchResult, ToolIndex};

/// What search and the tool list know about one tool.
///
/// The field order is the order the list shows tools in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ToolRecord {
    /// Display name of the server that offers the tool.
    pub server: String,
    /// Full name the tool is called by, such as `mcp__github__create_issue`.
    pub name: String,
    pub description: String,
    /// Names of the tool's parameters.
    pub params: Vec<String>,
}
