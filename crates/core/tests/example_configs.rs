//! The example config files shipped at the repo root must stay loadable.

use assistant_core::types::agent::{OrgConfig, ServerConfig};
use assistant_core::types::llm::LlmProviderKind;

#[test]
fn server_toml_example_parses() {
    toml::from_str::<ServerConfig>(include_str!("../../../server.toml")).unwrap();
}

#[test]
fn org_toml_example_parses_with_the_ollama_default() {
    let org: OrgConfig = toml::from_str(include_str!("../../../org.toml")).unwrap();
    assert_eq!(org.llm.provider, LlmProviderKind::Ollama);
}

#[test]
fn the_docs_mcp_server_examples_load() {
    let docs = [
        include_str!("../../../docs/mcp.md"),
        include_str!("../../../docs/tool-permissions.md"),
        include_str!("../../../docs/operations/configuration.md"),
    ];
    let examples: Vec<&str> = docs
        .iter()
        .flat_map(|doc| doc.split("```toml\n").skip(1))
        .filter_map(|rest| rest.split("```").next())
        .filter(|block| block.contains("[[mcp.servers]]"))
        .collect();
    assert!(!examples.is_empty(), "the docs show no MCP server");
    for example in examples {
        let server: ServerConfig =
            toml::from_str(example).unwrap_or_else(|error| panic!("{error}\nin:\n{example}"));
        server.mcp.validate().unwrap();
    }
}
