//! `[browser]` configuration section.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::permissions::deserialize_in_range;

/// The built-in browser (`[browser]` in `server.toml`), shared by every org
/// and space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BrowserConfig {
    /// Whether the `browser` tool is offered when a browser is installed.
    pub enabled: bool,
    /// The browser to run. By default an installed Chrome, Chromium or Edge.
    pub executable: Option<PathBuf>,
    /// Browsers running at once, one per conversation (`1..=64`).
    #[serde(deserialize_with = "deserialize_max_sessions")]
    pub max_sessions: usize,
    /// Seconds an unused browser stays open (`10..=3600`).
    #[serde(deserialize_with = "deserialize_idle_timeout_secs")]
    pub idle_timeout_secs: u64,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            executable: None,
            max_sessions: 4,
            idle_timeout_secs: 300,
        }
    }
}

fn deserialize_max_sessions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    deserialize_in_range(d, "max_sessions", 1..=64)
}

fn deserialize_idle_timeout_secs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    deserialize_in_range(d, "idle_timeout_secs", 10..=3600)
}
