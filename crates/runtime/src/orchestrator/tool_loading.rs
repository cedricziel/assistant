//! Sends the schemas of MCP tools only once the model wants them.
//!
//! Connected MCP servers can bring hundreds of tools, and every request would
//! carry all their schemas. When they are large, a turn offers
//! [`LOAD_TOOLS`] instead, and its system prompt lists them by name. A tool that the
//! conversation has loaded or called is offered with its schema. Loading only
//! changes what the model is shown: calls pass the same checks either way.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use serde_json::{Value, json};

use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{ChatHistoryMessage, ToolHandler, ToolOutput, ToolSpec};
use assistant_tool_executor::ToolOverlay;

pub(crate) const LOAD_TOOLS: &str = "load-tools";

const MCP_PREFIX: &str = "mcp__";

/// The MCP tools of a turn are sent outright up to this many characters of
/// names, descriptions and schemas, about 5000 tokens.
const INLINE_CHARS: usize = 20_000;

/// How much of a tool's description the list of unloaded tools shows.
const SUMMARY_CHARS: usize = 80;

/// The tools one turn offers its model.
pub(crate) struct TurnTools {
    specs: Vec<ToolSpec>,
    /// Names offered only once the conversation uses them.
    deferred: HashSet<String>,
    /// Lists the deferred tools. It is not part of the loader's description
    /// because some providers limit those to 1024 characters.
    listing: String,
}

impl TurnTools {
    /// Offers every spec as it is.
    pub(crate) fn all(specs: Vec<ToolSpec>) -> Self {
        Self {
            specs,
            deferred: HashSet::new(),
            listing: String::new(),
        }
    }

    /// Holds back large MCP tools and adds the tool that loads them to
    /// `overlay`, so that the turn can run it.
    pub(crate) fn on_demand(mut specs: Vec<ToolSpec>, overlay: &mut ToolOverlay) -> Self {
        let mcp: Vec<&ToolSpec> = specs
            .iter()
            .filter(|spec| spec.name.starts_with(MCP_PREFIX))
            .collect();
        if mcp.iter().map(|spec| chars_sent(spec)).sum::<usize>() <= INLINE_CHARS {
            return Self::all(specs);
        }
        let deferred: HashSet<String> = mcp.iter().map(|spec| spec.name.clone()).collect();
        let listing = list(&mcp);
        let loader = Arc::new(LoadTools {
            names: deferred.clone(),
        });
        specs.push(ToolSpec {
            name: loader.name().to_owned(),
            description: loader.description().to_owned(),
            params_schema: loader.params_schema(),
            is_mutating: loader.is_mutating(),
            requires_confirmation: loader.requires_confirmation(),
            requires_rich_client: loader.requires_rich_client(),
            mcp_policy: None,
        });
        overlay.insert(loader);
        Self {
            specs,
            deferred,
            listing,
        }
    }

    /// `prompt` with the list of tools that can be loaded, if there are any.
    pub(crate) fn add_listing(&self, mut prompt: String) -> String {
        prompt.push_str(&self.listing);
        prompt
    }

    /// The specs for the next request. What `history` has loaded or called
    /// stays offered for the rest of the turn, even if compaction drops it.
    pub(crate) fn offered(&mut self, history: &[ChatHistoryMessage]) -> Vec<ToolSpec> {
        if !self.deferred.is_empty() {
            for name in used_names(history) {
                self.deferred.remove(name);
            }
        }
        self.specs
            .iter()
            .filter(|spec| !self.deferred.contains(&spec.name))
            .cloned()
            .collect()
    }
}

fn chars_sent(spec: &ToolSpec) -> usize {
    [
        spec.name.as_str(),
        &spec.description,
        &spec.params_schema.to_string(),
    ]
    .iter()
    .map(|text| text.chars().count())
    .sum()
}

/// Names of the tools `history` called, or asked [`LOAD_TOOLS`] for.
fn used_names(history: &[ChatHistoryMessage]) -> impl Iterator<Item = &str> {
    history
        .iter()
        .filter_map(|message| match message {
            ChatHistoryMessage::AssistantToolCalls { items, .. } => Some(items),
            _ => None,
        })
        .flatten()
        .flat_map(|call| {
            let loaded = (call.name == LOAD_TOOLS)
                .then(|| call.params.get("names").and_then(Value::as_array))
                .flatten();
            std::iter::once(call.name.as_str())
                .chain(loaded.into_iter().flatten().filter_map(Value::as_str))
        })
}

fn list(tools: &[&ToolSpec]) -> String {
    let mut out = format!(
        "\n\n## Tools you can load\n\n\
         These tools of connected MCP servers are available. Before you call one \
         that is not in your tool list, load it with `{LOAD_TOOLS}`.\n"
    );
    for tool in tools {
        let words: Vec<&str> = tool.description.split_whitespace().collect();
        let summary: String = words.join(" ").chars().take(SUMMARY_CHARS).collect();
        out.push_str(&format!("\n- {}: {summary}", tool.name));
    }
    out
}

struct LoadTools {
    names: HashSet<String>,
}

#[async_trait]
impl ToolHandler for LoadTools {
    fn name(&self) -> &str {
        LOAD_TOOLS
    }

    fn description(&self) -> &str {
        "Load tools of connected MCP servers, named in your instructions, so that \
         you can call them. Load every tool you expect to need in one call, then \
         call them by name."
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "names": {
                    "type": "array",
                    "items": {"type": "string"},
                    "minItems": 1,
                    "description": "Full names of the tools to load."
                }
            },
            "required": ["names"]
        })
    }

    /// The turn reads the loaded names from the call itself, so this only
    /// reports on them.
    async fn run(
        &self,
        params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let names: Vec<&str> = params
            .get("names")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if names.is_empty() {
            return Ok(ToolOutput::error("'names' must list at least one tool"));
        }
        let (known, unknown): (Vec<&str>, Vec<&str>) = names
            .into_iter()
            .partition(|name| self.names.contains(*name));
        let mut lines = Vec::new();
        if !known.is_empty() {
            lines.push(format!("Loaded: {}. Call them by name.", known.join(", ")));
        }
        if unknown.is_empty() {
            return Ok(ToolOutput::success(lines.join("\n")));
        }
        lines.push(format!("No such tool: {}.", unknown.join(", ")));
        Ok(ToolOutput::error(lines.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use assistant_core::ToolCallItem;
    use uuid::Uuid;

    use assistant_core::types::conversation::Interface;

    use super::*;

    fn spec(name: &str, schema_chars: usize) -> ToolSpec {
        ToolSpec {
            name: name.into(),
            description: format!("First line of {name}\nsecond line"),
            params_schema: json!({"description": "x".repeat(schema_chars)}),
            is_mutating: true,
            requires_confirmation: true,
            requires_rich_client: false,
            mcp_policy: None,
        }
    }

    fn large() -> Vec<ToolSpec> {
        vec![
            spec("file-read", INLINE_CHARS),
            spec("mcp__a__one", INLINE_CHARS),
            spec("mcp__a__two", 10),
        ]
    }

    fn called(name: &str, params: Value) -> ChatHistoryMessage {
        ChatHistoryMessage::AssistantToolCalls {
            items: vec![ToolCallItem {
                name: name.into(),
                params,
                id: None,
                via: None,
            }],
            provider_state: None,
        }
    }

    fn names(specs: &[ToolSpec]) -> Vec<&str> {
        specs.iter().map(|spec| spec.name.as_str()).collect()
    }

    #[test]
    fn small_mcp_tools_are_sent_outright() {
        let mut overlay = ToolOverlay::default();
        let specs = vec![spec("file-read", INLINE_CHARS), spec("mcp__a__one", 10)];
        let mut tools = TurnTools::on_demand(specs, &mut overlay);

        assert_eq!(names(&tools.offered(&[])), ["file-read", "mcp__a__one"]);
        assert!(overlay.is_empty(), "nothing to load, so no loader");
        assert_eq!(tools.add_listing("Base.".into()), "Base.");
    }

    #[test]
    fn large_mcp_tools_are_listed_by_the_loader() {
        let mut overlay = ToolOverlay::default();
        let mut tools = TurnTools::on_demand(large(), &mut overlay);

        let offered = tools.offered(&[]);
        assert_eq!(names(&offered), ["file-read", LOAD_TOOLS]);
        assert!(offered[1].description.len() <= 1024);
        let prompt = tools.add_listing("Base.".into());
        assert!(
            prompt.starts_with("Base.\n\n")
                && prompt.contains("\n- mcp__a__two: First line of mcp__a__two second line"),
            "{prompt}"
        );
        assert!(overlay.get(LOAD_TOOLS).is_some(), "the turn can run it");
    }

    #[test]
    fn loaded_and_called_tools_are_offered() {
        let mut overlay = ToolOverlay::default();
        for message in [
            called(
                LOAD_TOOLS,
                json!({"names": ["mcp__a__two", "mcp__x__gone"]}),
            ),
            called("mcp__a__two", json!({})),
        ] {
            let mut tools = TurnTools::on_demand(large(), &mut overlay);
            assert_eq!(
                names(&tools.offered(&[message])),
                ["file-read", "mcp__a__two", LOAD_TOOLS]
            );
            assert!(
                names(&tools.offered(&[])).contains(&"mcp__a__two"),
                "compaction must not take a loaded tool away mid-turn"
            );
        }
    }

    #[tokio::test]
    async fn loading_reports_unknown_names() {
        let mut overlay = ToolOverlay::default();
        TurnTools::on_demand(large(), &mut overlay);
        let loader = overlay.get(LOAD_TOOLS).unwrap();
        let ctx = ExecutionContext {
            conversation_id: Uuid::nil(),
            agent_id: "p".into(),
            turn: 0,
            interface: Interface::Web,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        };
        let load = |names: Value| loader.run(HashMap::from([("names".to_owned(), names)]), &ctx);

        let ok = load(json!(["mcp__a__one"])).await.unwrap();
        assert!(ok.success, "{}", ok.content);

        let mixed = load(json!(["mcp__a__one", "nope"])).await.unwrap();
        assert!(!mixed.success);
        assert!(mixed.content.contains("Loaded: mcp__a__one"));
        assert!(mixed.content.contains("No such tool: nope"));

        assert!(!load(json!([])).await.unwrap().success);
    }
}
