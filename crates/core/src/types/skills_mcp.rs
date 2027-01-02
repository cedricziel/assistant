//! Configuration for skill discovery and external MCP server connections.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::default_true;
use crate::integrations::ToolPolicy;

// ── Skills ────────────────────────────────────────────────────────────────────

/// Skills configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillsConfig {
    /// Extra directories to scan for Agent Skills.
    /// Defaults cover Claude Code / NanoClaw shared skill folders.
    #[serde(default = "default_skill_extra_dirs")]
    pub extra_dirs: Vec<String>,
}

impl Default for SkillsConfig {
    fn default() -> Self {
        Self {
            extra_dirs: default_skill_extra_dirs(),
        }
    }
}

fn default_skill_extra_dirs() -> Vec<String> {
    vec![
        "~/.claude/skills".to_string(),
        "./.claude/skills".to_string(),
    ]
}

// ── MCP ───────────────────────────────────────────────────────────────────────

/// MCP configuration — covers external MCP client connections.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct McpConfig {
    /// External MCP servers to connect to as a client.
    /// Each entry spawns a connection at startup and bridges the server's tools
    /// into the assistant's tool registry.
    #[serde(default)]
    pub servers: Vec<McpServerEntry>,
}

/// Server names starting with one of these would collide with integration
/// tools, which are named `mcp__{layer}_{slug}__{tool}`.
pub const RESERVED_MCP_SERVER_PREFIXES: [&str; 3] = ["org_", "space_", "user_"];

impl McpConfig {
    /// Fails when a server is named with a prefix reserved for integration
    /// tools, or has a tool timeout of zero.
    pub fn validate(&self) -> anyhow::Result<()> {
        if let Some((server, prefix)) = self
            .servers
            .iter()
            .find_map(|s| Some((s, s.reserved_prefix()?)))
        {
            anyhow::bail!(
                "MCP server '{}' uses the reserved prefix '{prefix}': names starting with {} are reserved for integration tools",
                server.name,
                RESERVED_MCP_SERVER_PREFIXES.join(", ")
            );
        }
        if let Some(server) = self.servers.iter().find(|s| s.tool_timeout_secs == Some(0)) {
            anyhow::bail!(
                "MCP server '{}' sets tool_timeout_secs = 0: the timeout must be at least 1 second",
                server.name
            );
        }
        Ok(())
    }
}

/// An external MCP server the assistant connects to as a client.
///
/// Tools discovered from the server are registered with the prefix
/// `mcp__{name}__{tool_name}` to avoid collisions with builtin tools.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "RawMcpServerEntry")]
pub struct McpServerEntry {
    /// Unique name for this server (used in tool prefix).
    /// Must be a valid identifier: lowercase alphanumeric + hyphens.
    pub name: String,
    /// Transport configuration — determines how we connect to the server.
    #[serde(flatten)]
    pub transport: McpTransportConfig,
    /// Extra environment variables passed to stdio-spawned servers.
    /// Values may reference environment variables with `${VAR}` syntax.
    pub env: HashMap<String, String>,
    /// Whether this server is enabled (default: true).
    pub enabled: bool,
    /// Trust level controlling safety-gate behaviour for this server's tools.
    pub trust: McpTrustLevel,
    /// What the operator set for the server's tools, by the server's own tool
    /// names.
    pub tools: BTreeMap<String, ToolPolicy>,
    /// Longest a tool call to this server may take, task polling included.
    /// Unset keeps the client's default.
    pub tool_timeout_secs: Option<u64>,
}

/// [`McpServerEntry`] as written, so that an invalid tool setting can be
/// reported with the server and the tool it belongs to.
#[derive(Deserialize)]
struct RawMcpServerEntry {
    name: String,
    #[serde(flatten)]
    transport: McpTransportConfig,
    #[serde(default)]
    env: HashMap<String, String>,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    trust: McpTrustLevel,
    #[serde(default)]
    tools: BTreeMap<String, toml::Value>,
    #[serde(default)]
    tool_timeout_secs: Option<u64>,
}

impl TryFrom<RawMcpServerEntry> for McpServerEntry {
    type Error = String;

    fn try_from(raw: RawMcpServerEntry) -> Result<Self, String> {
        let tools = raw
            .tools
            .into_iter()
            .map(|(tool, value)| {
                let policy = value.as_str().and_then(|value| value.parse().ok());
                match policy {
                    Some(policy) => Ok((tool, policy)),
                    None => Err(format!(
                        "MCP server '{}': tools.{tool} is {value}; use allow, ask or block",
                        raw.name
                    )),
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            name: raw.name,
            transport: raw.transport,
            env: raw.env,
            enabled: raw.enabled,
            trust: raw.trust,
            tools,
            tool_timeout_secs: raw.tool_timeout_secs,
        })
    }
}

impl McpServerEntry {
    /// The reserved prefix this server's name starts with, if any.
    pub fn reserved_prefix(&self) -> Option<&'static str> {
        RESERVED_MCP_SERVER_PREFIXES
            .into_iter()
            .find(|prefix| self.name.starts_with(prefix))
    }
}

/// How to connect to an external MCP server.
///
/// Uses `#[serde(untagged)]` for compatibility with the standard MCP
/// configuration format (Claude Desktop, VS Code, etc.).  Serde tries
/// variants in order: if `command` is present the entry is treated as
/// `Stdio`; otherwise `url` selects `Http`.  If a config entry contains
/// *both* `command` and `url`, `Stdio` wins and `url` is silently
/// ignored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum McpTransportConfig {
    /// Spawn a local subprocess; communicate via JSON-RPC over stdin/stdout.
    Stdio {
        /// Command and its arguments (e.g. `["npx", "-y", "@mcp/server-github"]`).
        command: Vec<String>,
    },
    /// Connect to a remote Streamable HTTP endpoint.
    Http {
        /// Server URL (e.g. `"https://example.com/mcp"`).
        url: String,
        /// Extra HTTP headers sent with every request.
        /// Values may reference environment variables with `${VAR}` syntax.
        #[serde(default)]
        headers: HashMap<String, String>,
    },
}

/// Trust level for tools from an external MCP server.
///
/// Controls whether the safety gate requires user confirmation before executing
/// a tool call from this server.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum McpTrustLevel {
    /// Every tool call requires explicit user confirmation (default).
    #[default]
    Confirm,
    /// Tools may run without confirmation (use for trusted, read-only servers).
    Trust,
}

#[cfg(test)]
mod tests {
    use super::{McpConfig, McpTransportConfig, McpTrustLevel};

    #[test]
    fn mcp_config_stdio_server() {
        let toml_str = r#"
            [[servers]]
            name = "github"
            command = ["npx", "-y", "@modelcontextprotocol/server-github"]

            [servers.env]
            GITHUB_TOKEN = "gh-token-123"
        "#;
        let cfg: McpConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(cfg.servers.len(), 1);
        let s = &cfg.servers[0];
        assert_eq!(s.name, "github");
        assert!(s.enabled);
        assert_eq!(s.trust, McpTrustLevel::Confirm);
        match &s.transport {
            McpTransportConfig::Stdio { command } => {
                assert_eq!(
                    command,
                    &["npx", "-y", "@modelcontextprotocol/server-github"]
                );
            }
            other => panic!("expected Stdio, got {other:?}"),
        }
        assert_eq!(s.env.get("GITHUB_TOKEN").unwrap(), "gh-token-123");
    }

    #[test]
    fn mcp_config_http_server() {
        let toml_str = r#"
            [[servers]]
            name = "remote-db"
            url = "https://db.example.com/mcp"
            trust = "trust"

            [servers.headers]
            Authorization = "Bearer secret"
        "#;
        let cfg: McpConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(cfg.servers.len(), 1);
        let s = &cfg.servers[0];
        assert_eq!(s.name, "remote-db");
        assert_eq!(s.trust, McpTrustLevel::Trust);
        match &s.transport {
            McpTransportConfig::Http { url, headers } => {
                assert_eq!(url, "https://db.example.com/mcp");
                assert_eq!(headers.get("Authorization").unwrap(), "Bearer secret");
            }
            other => panic!("expected Http, got {other:?}"),
        }
    }

    #[test]
    fn mcp_config_multiple_servers() {
        let toml_str = r#"
            [[servers]]
            name = "fs"
            command = ["mcp-server-fs", "/tmp"]

            [[servers]]
            name = "api"
            url = "https://api.example.com/mcp"
            enabled = false
        "#;
        let cfg: McpConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(cfg.servers.len(), 2);
        assert!(cfg.servers[0].enabled);
        assert!(!cfg.servers[1].enabled);
    }

    #[test]
    fn mcp_config_tool_timeout_is_unset_unless_configured() {
        let toml_str = r#"
            [[servers]]
            name = "default"
            command = ["x"]

            [[servers]]
            name = "slow"
            url = "https://slow.example.com/mcp"
            tool_timeout_secs = 600
        "#;
        let cfg: McpConfig = toml::from_str(toml_str).unwrap();
        let timeouts: Vec<_> = cfg.servers.iter().map(|s| s.tool_timeout_secs).collect();
        assert_eq!(timeouts, [None, Some(600)]);
    }

    #[test]
    fn mcp_config_no_servers_section_defaults_empty() {
        let toml_str = r#""#;
        let cfg: McpConfig = toml::from_str(toml_str).unwrap();
        assert!(cfg.servers.is_empty());
    }

    #[test]
    fn mcp_trust_level_default_is_confirm() {
        let level = McpTrustLevel::default();
        assert_eq!(level, McpTrustLevel::Confirm);
    }
}
