//! [`ToolOverlay`]: tools that exist for one turn only.
//!
//! The executor's registry is shared by every turn of a space, so a tool that
//! depends on who is asking (a user's own integration, say) cannot live there.
//! A turn builds an overlay, owns it, and passes it to
//! [`ToolExecutor::to_specs_with`](crate::ToolExecutor::to_specs_with) and
//! [`ToolExecutor::execute_with`](crate::ToolExecutor::execute_with). Nothing
//! is shared between overlays, so two turns cannot see each other's tools.

use std::collections::HashMap;
use std::sync::Arc;

use assistant_core::permission::McpPolicy;
use assistant_core::{ToolHandler, ToolSpec};

/// Extra tool handlers visible to the turn that owns the overlay.
#[derive(Clone, Default)]
pub struct ToolOverlay {
    handlers: HashMap<String, Arc<dyn ToolHandler>>,
}

impl ToolOverlay {
    /// A later handler replaces an earlier one with the same name.
    pub fn new(handlers: Vec<Arc<dyn ToolHandler>>) -> Self {
        Self {
            handlers: handlers
                .into_iter()
                .map(|handler| (handler.name().to_owned(), handler))
                .collect(),
        }
    }

    /// Replaces an earlier handler with the same name.
    pub fn insert(&mut self, handler: Arc<dyn ToolHandler>) {
        self.handlers.insert(handler.name().to_owned(), handler);
    }

    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }

    pub fn get(&self, name: &str) -> Option<&Arc<dyn ToolHandler>> {
        self.handlers.get(name)
    }

    pub fn handlers(&self) -> impl Iterator<Item = &Arc<dyn ToolHandler>> {
        self.handlers.values()
    }
}

/// Whether a tool may appear in a listing: a blocked MCP tool never does.
pub(crate) fn is_listed(spec: &ToolSpec) -> bool {
    spec.mcp_policy != Some(McpPolicy::Block)
}

pub(crate) fn spec_of(handler: &Arc<dyn ToolHandler>) -> ToolSpec {
    ToolSpec {
        name: handler.name().to_string(),
        description: handler.description().to_string(),
        params_schema: handler.params_schema(),
        is_mutating: handler.is_mutating(),
        requires_confirmation: handler.requires_confirmation(),
        requires_rich_client: handler.requires_rich_client(),
        mcp_policy: handler.mcp_policy(),
    }
}
