//! `[sandbox]` configuration section.

use serde::{Deserialize, Serialize};

use super::permissions::deserialize_in_range;

/// How many code runs the process holds (`[sandbox]` in `server.toml`).
/// Every org and space shares these; the per-run limits are in
/// `[permissions.limits]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SandboxConfig {
    /// Runs executing at once (`1..=512`). The engine holds at most 1,000
    /// interpreters in a process and fails runs past that.
    #[serde(deserialize_with = "deserialize_max_concurrent_runs")]
    pub max_concurrent_runs: usize,
    /// Runs started and not yet finished, including those waiting for a slot or
    /// an approval (`1..=1024`).
    #[serde(deserialize_with = "deserialize_max_unfinished_runs")]
    pub max_unfinished_runs: usize,
    /// Seconds a run waits for a slot before it gives up (`1..=3600`).
    #[serde(deserialize_with = "deserialize_queue_timeout_secs")]
    pub queue_timeout_secs: u64,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            max_concurrent_runs: 4,
            max_unfinished_runs: 16,
            queue_timeout_secs: 30,
        }
    }
}

fn deserialize_max_concurrent_runs<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<usize, D::Error> {
    deserialize_in_range(d, "max_concurrent_runs", 1..=512)
}

fn deserialize_max_unfinished_runs<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<usize, D::Error> {
    deserialize_in_range(d, "max_unfinished_runs", 1..=1024)
}

fn deserialize_queue_timeout_secs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    deserialize_in_range(d, "queue_timeout_secs", 1..=3600)
}
