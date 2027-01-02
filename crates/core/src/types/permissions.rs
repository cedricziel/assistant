//! `[permissions]` configuration section.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::permission::Rule;
use crate::sandbox::{CodeLimit, CodeLimits};
use crate::secret::Secret;

/// Tool-permission configuration (`[permissions]` in `org.toml`).
///
/// Rules use the grammar `tool-name` or `tool-name(pattern)`; see
/// [`crate::permission`]. Config rules are *added* to the built-in rules;
/// they cannot remove a built-in deny.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionsConfig {
    /// Rules that always deny. Evaluated first; never reach the decision model.
    #[serde(default)]
    pub deny: Vec<Rule>,
    /// Rules that force the human-confirmation path.
    #[serde(default)]
    pub ask: Vec<Rule>,
    /// Rules that allow without further checks (deny and ask still win).
    #[serde(default)]
    pub allow: Vec<Rule>,
    /// Extra directories (besides the persona workspace) file tools may use.
    #[serde(default)]
    pub workspace_roots: Vec<String>,
    /// Resource limits for `bash`, `process` and sandboxed code.
    #[serde(default)]
    pub limits: LimitsConfig,
    /// Decision model consulted for calls the static rules leave undecided.
    #[serde(default)]
    pub decision_model: DecisionModelConfig,
    /// Seconds an approval or question waits for the user before it expires
    /// (`30..=3600`).
    #[serde(
        default = "default_interaction_timeout_secs",
        deserialize_with = "deserialize_interaction_timeout"
    )]
    pub interaction_timeout_secs: u64,
}

const DEFAULT_INTERACTION_TIMEOUT_SECS: u64 = 600;
const INTERACTION_TIMEOUT_RANGE: std::ops::RangeInclusive<u64> = 30..=3600;

fn default_interaction_timeout_secs() -> u64 {
    DEFAULT_INTERACTION_TIMEOUT_SECS
}

impl Default for PermissionsConfig {
    fn default() -> Self {
        Self {
            deny: Vec::new(),
            ask: Vec::new(),
            allow: Vec::new(),
            workspace_roots: Vec::new(),
            limits: LimitsConfig::default(),
            decision_model: DecisionModelConfig::default(),
            interaction_timeout_secs: DEFAULT_INTERACTION_TIMEOUT_SECS,
        }
    }
}

fn deserialize_interaction_timeout<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<u64, D::Error> {
    deserialize_in_range(d, "interaction_timeout_secs", INTERACTION_TIMEOUT_RANGE)
}

/// A number within `range`; the error names `key`.
pub(super) fn deserialize_in_range<'de, D, T>(
    d: D,
    key: &str,
    range: std::ops::RangeInclusive<T>,
) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + PartialOrd + std::fmt::Display,
{
    let value = T::deserialize(d)?;
    if range.contains(&value) {
        Ok(value)
    } else {
        Err(serde::de::Error::custom(format!(
            "{key} {value} must be within {}..={}",
            range.start(),
            range.end()
        )))
    }
}

/// The decision model (`[permissions.decision_model]`).
///
/// Disabled by default. When enabled, calls no static rule decides are sent to
/// a Jev model; a call is approved only if every answer scores at least
/// `threshold`. Anything else (low score, error, timeout) falls back to the
/// human / deny path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DecisionModelConfig {
    pub enabled: bool,
    /// Pinned model id, e.g. `typesafe/jev-1.13`. `latest` aliases are rejected.
    #[serde(deserialize_with = "deserialize_pinned_model")]
    pub model: String,
    /// Minimum score (0 < t <= 1) every answer must reach to approve.
    #[serde(deserialize_with = "deserialize_threshold")]
    pub threshold: f32,
    /// Request timeout; a timeout counts as "not approved".
    pub timeout_secs: u64,
    /// Decisions endpoint.
    pub base_url: String,
    /// API key. When unset, the `[llm]` key is reused if `[llm]` is
    /// OpenRouter, and `api_key_env` is read last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<Secret>,
    /// Environment variable holding the API key.
    pub api_key_env: String,
}

impl Default for DecisionModelConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model: "typesafe/jev-1.13".to_string(),
            threshold: 0.9,
            timeout_secs: 8,
            base_url: "https://openrouter.ai/api/alpha/decisions".to_string(),
            api_key: None,
            api_key_env: "OPENROUTER_API_KEY".to_string(),
        }
    }
}

fn deserialize_pinned_model<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let model = String::deserialize(d)?;
    let version = model.rsplit('-').next().unwrap_or("");
    if model.to_ascii_lowercase().contains("latest")
        || !version.starts_with(|c: char| c.is_ascii_digit())
    {
        return Err(serde::de::Error::custom(format!(
            "decision_model.model '{model}' is not pinned to a version (expected e.g. typesafe/jev-1.13)"
        )));
    }
    Ok(model)
}

fn deserialize_threshold<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let t = f32::deserialize(d)?;
    if t > 0.0 && t <= 1.0 {
        Ok(t)
    } else {
        Err(serde::de::Error::custom(format!(
            "decision_model.threshold {t} must be in (0, 1]"
        )))
    }
}

/// Resource limits enforced by the `bash` and `process` tools and on
/// sandboxed code (`[permissions.limits]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LimitsConfig {
    /// Upper bound for `bash` `timeout_secs`; larger requests are clamped.
    pub bash_max_timeout_secs: u64,
    /// Characters of stdout/stderr `bash` keeps (the tail); the rest is dropped
    /// while the command runs.
    pub bash_max_output_chars: usize,
    /// A `process` session idle this long is killed and forgotten.
    pub process_ttl_secs: u64,
    /// Maximum number of running `process` sessions.
    pub process_max_sessions: usize,
    /// Stored `process` output lines are truncated to this many characters.
    pub process_max_line_chars: usize,
    /// CPU work one code run may do, in WebAssembly instructions.
    #[serde(deserialize_with = "deserialize_code_max_instructions")]
    pub code_max_instructions: u64,
    /// Seconds a code run may execute (`1..=3600`). Waiting does not count.
    #[serde(deserialize_with = "deserialize_code_max_active_secs")]
    pub code_max_active_secs: u64,
    /// Memory of a code run's interpreter (`1..=4096`, the most a 32-bit
    /// WebAssembly guest can address).
    #[serde(deserialize_with = "deserialize_code_max_memory_mb")]
    pub code_max_memory_mb: u64,
    /// Characters of each output stream of a code run sent to the LLM (the
    /// tail).
    #[serde(deserialize_with = "deserialize_code_max_output_chars")]
    pub code_max_output_chars: usize,
    /// Tool calls one code run may make. Calls above it fail without running.
    #[serde(deserialize_with = "deserialize_code_max_tool_calls")]
    pub code_max_tool_calls: usize,
    /// Seconds from the start of a code run to its end, waits for approval
    /// included (`1..=86400`).
    #[serde(deserialize_with = "deserialize_code_max_total_secs")]
    pub code_max_total_secs: u64,
    /// Memory of the commands a shell run starts, together (`1..=4096`). The
    /// shell itself has `code_max_memory_mb`.
    #[serde(deserialize_with = "deserialize_shell_max_command_memory_mb")]
    pub shell_max_command_memory_mb: u64,
}

fn deserialize_code_max_instructions<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<u64, D::Error> {
    deserialize_in_range(d, "code_max_instructions", 1..=u64::MAX)
}

fn deserialize_code_max_active_secs<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<u64, D::Error> {
    deserialize_in_range(d, "code_max_active_secs", 1..=3600)
}

fn deserialize_code_max_memory_mb<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    deserialize_in_range(d, "code_max_memory_mb", 1..=4096)
}

fn deserialize_code_max_output_chars<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<usize, D::Error> {
    deserialize_in_range(d, "code_max_output_chars", 1..=usize::MAX)
}

fn deserialize_code_max_tool_calls<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<usize, D::Error> {
    deserialize_in_range(d, "code_max_tool_calls", 1..=usize::MAX)
}

fn deserialize_code_max_total_secs<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<u64, D::Error> {
    deserialize_in_range(d, "code_max_total_secs", 1..=86_400)
}

fn deserialize_shell_max_command_memory_mb<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<u64, D::Error> {
    deserialize_in_range(d, "shell_max_command_memory_mb", 1..=4096)
}

impl Default for LimitsConfig {
    fn default() -> Self {
        Self {
            bash_max_timeout_secs: 600,
            bash_max_output_chars: 200_000,
            process_ttl_secs: 3_600,
            process_max_sessions: 16,
            process_max_line_chars: 4_000,
            code_max_instructions: 50_000_000_000,
            code_max_active_secs: 120,
            code_max_memory_mb: 128,
            code_max_output_chars: 50_000,
            code_max_tool_calls: 100,
            code_max_total_secs: 1_800,
            shell_max_command_memory_mb: 128,
        }
    }
}

impl LimitsConfig {
    /// `label:` and one output of a code run, cut to its last
    /// `code_max_output_chars` characters with a notice when longer.
    pub fn code_output_section(&self, label: &str, text: &str) -> String {
        let cap = self.code_max_output_chars;
        let total = text.chars().count();
        if total <= cap {
            return format!("{label}:\n{}", text.trim_end());
        }
        let tail: String = text.chars().skip(total - cap).collect();
        format!(
            "[{label} truncated — showing last {cap} of {total} chars]\n{label}:\n{}",
            tail.trim_end()
        )
    }

    /// Calls a code run may make to the host for tools, refused ones included.
    /// Far above `code_max_tool_calls`, so that only a runaway script gets
    /// there.
    fn code_max_tool_requests(&self) -> usize {
        self.code_max_tool_calls.saturating_mul(10).max(1_000)
    }

    /// [`Self::code_limit_notice`] for a shell run, which has memory of its
    /// own for its commands.
    pub fn shell_limit_notice(&self, limit: CodeLimit) -> String {
        match limit {
            CodeLimit::Memory => format!(
                "The run was stopped at its memory limit: the shell has code_max_memory_mb = {}, \
                 and its commands together shell_max_command_memory_mb = {}. Output may be \
                 incomplete. Process the data in smaller pieces.",
                self.code_max_memory_mb, self.shell_max_command_memory_mb
            ),
            other => self.code_limit_notice(other),
        }
    }

    /// Says which limit stopped a code run and which setting holds it.
    pub fn code_limit_notice(&self, limit: CodeLimit) -> String {
        let (what, key, value, advice) = match limit {
            CodeLimit::Instructions => (
                "CPU",
                "code_max_instructions",
                self.code_max_instructions,
                "Do less work in one run.",
            ),
            CodeLimit::ActiveTime => (
                "active time",
                "code_max_active_secs",
                self.code_max_active_secs,
                "Do less work in one run.",
            ),
            CodeLimit::Memory => (
                "memory",
                "code_max_memory_mb",
                self.code_max_memory_mb,
                "Process the data in smaller pieces.",
            ),
            CodeLimit::ToolRequests => {
                return format!(
                    "The run was stopped because it made more than {} tool requests, refused and \
                     cancelled ones included (ten times code_max_tool_calls = {}, and at least \
                     1000). Make fewer tool calls in one run.",
                    self.code_max_tool_requests(),
                    self.code_max_tool_calls
                );
            }
            CodeLimit::TotalTime => {
                return format!(
                    "The run was stopped {0} seconds after it started, waits for approval \
                     included (code_max_total_secs = {0}). An approval still open is cancelled, \
                     and tools that already ran are not undone.",
                    self.code_max_total_secs
                );
            }
        };
        format!("The run was stopped at its {what} limit ({key} = {value}). {advice}")
    }
}

impl From<&LimitsConfig> for CodeLimits {
    fn from(limits: &LimitsConfig) -> Self {
        Self {
            max_instructions: limits.code_max_instructions,
            max_active_time: Duration::from_secs(limits.code_max_active_secs),
            max_memory_bytes: limits.code_max_memory_mb * 1024 * 1024,
            max_command_memory_bytes: limits.shell_max_command_memory_mb * 1024 * 1024,
            max_tool_requests: limits.code_max_tool_requests(),
            max_total_time: Duration::from_secs(limits.code_max_total_secs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output_cap(code_max_output_chars: usize) -> LimitsConfig {
        LimitsConfig {
            code_max_output_chars,
            ..LimitsConfig::default()
        }
    }

    #[test]
    fn code_output_within_the_cap_is_labelled_whole() {
        assert_eq!(
            output_cap(6).code_output_section("stdout", "héllo\n"),
            "stdout:\nhéllo"
        );
    }

    #[test]
    fn code_output_over_the_cap_keeps_the_tail_and_says_so() {
        assert_eq!(
            output_cap(3).code_output_section("stdout", "héllo"),
            "[stdout truncated — showing last 3 of 5 chars]\nstdout:\nllo"
        );
    }

    #[test]
    fn a_code_limit_notice_names_the_setting_that_was_reached() {
        let limits = LimitsConfig {
            code_max_memory_mb: 9,
            ..LimitsConfig::default()
        };

        assert_eq!(
            limits.code_limit_notice(CodeLimit::Memory),
            "The run was stopped at its memory limit (code_max_memory_mb = 9). \
             Process the data in smaller pieces."
        );
    }

    #[test]
    fn parses_from_toml() {
        let cfg: PermissionsConfig = toml::from_str(
            r#"
deny = ["bash(rm -rf *)"]
ask = ["bash(git push*)"]
allow = ["bash(git status*)"]
workspace_roots = ["~/scratch"]
"#,
        )
        .unwrap();
        assert_eq!(cfg.deny[0].as_str(), "bash(rm -rf *)");
        assert_eq!(cfg.workspace_roots, vec!["~/scratch"]);
    }

    #[test]
    fn invalid_rule_fails_naming_the_rule() {
        let err = toml::from_str::<PermissionsConfig>("allow = [\"bash(oops\"]")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("bash(oops"),
            "error should name the rule: {err}"
        );
    }

    #[test]
    fn interaction_timeout_defaults_to_ten_minutes() {
        assert_eq!(PermissionsConfig::default().interaction_timeout_secs, 600);
        let cfg: PermissionsConfig = toml::from_str("deny = []").unwrap();
        assert_eq!(cfg.interaction_timeout_secs, 600);
    }

    #[test]
    fn interaction_timeout_accepts_the_whole_range() {
        for secs in [30, 600, 3600] {
            let cfg: PermissionsConfig =
                toml::from_str(&format!("interaction_timeout_secs = {secs}")).unwrap();
            assert_eq!(cfg.interaction_timeout_secs, secs);
        }
    }

    #[test]
    fn out_of_range_interaction_timeouts_name_the_key() {
        for secs in [0, 29, 3601] {
            let err =
                toml::from_str::<PermissionsConfig>(&format!("interaction_timeout_secs = {secs}"))
                    .unwrap_err()
                    .to_string();
            assert!(
                err.contains("interaction_timeout_secs") && err.contains("30..=3600"),
                "{secs}: {err}"
            );
        }
    }

    #[test]
    fn limits_default_and_override() {
        let cfg: PermissionsConfig =
            toml::from_str("[limits]\nbash_max_timeout_secs = 30").unwrap();
        assert_eq!(cfg.limits.bash_max_timeout_secs, 30);
        assert_eq!(cfg.limits.process_max_sessions, 16);
    }

    #[test]
    fn code_limits_default_and_override() {
        let defaults = PermissionsConfig::default().limits;
        assert_eq!(defaults.code_max_instructions, 50_000_000_000);
        assert_eq!(defaults.code_max_active_secs, 120);
        assert_eq!(defaults.code_max_total_secs, 1_800);
        assert_eq!(defaults.code_max_memory_mb, 128);
        assert_eq!(defaults.code_max_output_chars, 50_000);
        assert_eq!(defaults.code_max_tool_calls, 100);

        let cfg: PermissionsConfig = toml::from_str(
            "[limits]\ncode_max_instructions = 1000\ncode_max_active_secs = 3600\n\
             code_max_memory_mb = 4096\ncode_max_output_chars = 10\ncode_max_tool_calls = 5\n\
             code_max_total_secs = 86400",
        )
        .unwrap();
        assert_eq!(cfg.limits.code_max_instructions, 1000);
        assert_eq!(cfg.limits.code_max_active_secs, 3600);
        assert_eq!(cfg.limits.code_max_memory_mb, 4096);
        assert_eq!(cfg.limits.code_max_output_chars, 10);
        assert_eq!(cfg.limits.code_max_tool_calls, 5);
        assert_eq!(cfg.limits.code_max_total_secs, 86_400);
    }

    #[test]
    fn shell_commands_have_a_memory_limit_of_their_own() {
        let defaults = CodeLimits::from(&PermissionsConfig::default().limits);
        assert_eq!(defaults.max_command_memory_bytes, 128 * 1024 * 1024);

        let cfg: PermissionsConfig =
            toml::from_str("[limits]\nshell_max_command_memory_mb = 4096").unwrap();

        assert_eq!(cfg.limits.shell_max_command_memory_mb, 4096);
        assert_eq!(
            CodeLimits::from(&cfg.limits).max_command_memory_bytes,
            4096 * 1024 * 1024
        );
    }

    #[test]
    fn a_shell_run_out_of_memory_names_both_memory_settings() {
        let limits = LimitsConfig {
            code_max_memory_mb: 9,
            shell_max_command_memory_mb: 7,
            ..LimitsConfig::default()
        };

        assert_eq!(
            limits.shell_limit_notice(CodeLimit::Memory),
            "The run was stopped at its memory limit: the shell has \
             code_max_memory_mb = 9, and its commands together \
             shell_max_command_memory_mb = 7. Output may be incomplete. Process the data in \
             smaller pieces."
        );
        assert_eq!(
            limits.shell_limit_notice(CodeLimit::Instructions),
            limits.code_limit_notice(CodeLimit::Instructions)
        );
    }

    #[test]
    fn out_of_range_code_limits_name_the_key() {
        for (key, value) in [
            ("code_max_instructions", 0),
            ("code_max_active_secs", 0),
            ("code_max_active_secs", 3601),
            ("code_max_memory_mb", 0),
            ("code_max_memory_mb", 4097),
            ("code_max_output_chars", 0),
            ("code_max_tool_calls", 0),
            ("code_max_total_secs", 0),
            ("code_max_total_secs", 86_401),
            ("shell_max_command_memory_mb", 0),
            ("shell_max_command_memory_mb", 4097),
        ] {
            let err = toml::from_str::<PermissionsConfig>(&format!("[limits]\n{key} = {value}"))
                .unwrap_err()
                .to_string();
            assert!(
                err.contains(&format!("{key} {value} must be")),
                "{key} = {value}: {err}"
            );
        }
    }

    #[test]
    fn a_run_may_make_ten_times_as_many_tool_requests_as_calls() {
        for (calls, requests) in [
            (1, 1000),
            (100, 1000),
            (500, 5000),
            (usize::MAX, usize::MAX),
        ] {
            let limits = LimitsConfig {
                code_max_tool_calls: calls,
                ..LimitsConfig::default()
            };

            assert_eq!(
                CodeLimits::from(&limits).max_tool_requests,
                requests,
                "code_max_tool_calls = {calls}"
            );
        }
    }

    #[test]
    fn the_tool_request_notice_names_the_setting_behind_it() {
        let limits = LimitsConfig {
            code_max_tool_calls: 200,
            ..LimitsConfig::default()
        };

        assert_eq!(
            limits.code_limit_notice(CodeLimit::ToolRequests),
            "The run was stopped because it made more than 2000 tool requests, refused and \
             cancelled ones included (ten times code_max_tool_calls = 200, and at least 1000). \
             Make fewer tool calls in one run."
        );
    }

    #[test]
    fn the_total_time_notice_says_what_became_of_the_run() {
        let limits = LimitsConfig {
            code_max_total_secs: 900,
            ..LimitsConfig::default()
        };

        assert_eq!(
            CodeLimits::from(&limits).max_total_time,
            std::time::Duration::from_secs(900)
        );
        assert_eq!(
            limits.code_limit_notice(CodeLimit::TotalTime),
            "The run was stopped 900 seconds after it started, waits for approval included \
             (code_max_total_secs = 900). An approval still open is cancelled, and tools that \
             already ran are not undone."
        );
    }

    #[test]
    fn default_code_limits_match_the_sandbox_defaults() {
        assert_eq!(
            CodeLimits::from(&LimitsConfig::default()),
            CodeLimits::default()
        );
    }

    #[test]
    fn decision_model_is_disabled_and_pinned_by_default() {
        let cfg = PermissionsConfig::default().decision_model;
        assert!(!cfg.enabled);
        assert_eq!(cfg.model, "typesafe/jev-1.13");
        assert_eq!(cfg.threshold, 0.9);
    }

    #[test]
    fn decision_model_parses_overrides() {
        let cfg: PermissionsConfig = toml::from_str(
            "[decision_model]\nenabled = true\nmodel = \"typesafe/jev-2.0\"\nthreshold = 0.8\ntimeout_secs = 3",
        )
        .unwrap();
        assert!(cfg.decision_model.enabled);
        assert_eq!(cfg.decision_model.model, "typesafe/jev-2.0");
        assert_eq!(cfg.decision_model.timeout_secs, 3);
    }

    #[test]
    fn decision_model_api_key_is_optional_and_parsed() {
        assert!(
            PermissionsConfig::default()
                .decision_model
                .api_key
                .is_none(),
            "no key by default; it is resolved at build time"
        );
        let cfg: PermissionsConfig =
            toml::from_str("[decision_model]\napi_key = \"sk-or-x\"").unwrap();
        assert_eq!(
            cfg.decision_model.api_key.as_ref().map(Secret::expose),
            Some("sk-or-x"),
            "api_key is read from [permissions.decision_model]"
        );
        assert!(
            !format!("{:?}", cfg.decision_model).contains("sk-or-x"),
            "the key must not leak through Debug"
        );
    }

    #[test]
    fn unpinned_model_ids_are_rejected() {
        for bad in [
            "typesafe/jev-latest",
            "typesafe/JEV-LATEST",
            "typesafe/jev",
            "jev-",
        ] {
            let toml = format!("[decision_model]\nmodel = \"{bad}\"");
            let err = toml::from_str::<PermissionsConfig>(&toml)
                .unwrap_err()
                .to_string();
            assert!(err.contains("not pinned"), "{bad}: {err}");
        }
    }

    #[test]
    fn out_of_range_thresholds_are_rejected() {
        for bad in ["0", "1.5", "-0.1"] {
            let toml = format!("[decision_model]\nthreshold = {bad}");
            assert!(toml::from_str::<PermissionsConfig>(&toml).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(toml::from_str::<PermissionsConfig>("alow = []").is_err());
    }

    #[test]
    fn assistant_config_defaults_to_empty_permissions() {
        let cfg: crate::types::agent::OrgConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.permissions, PermissionsConfig::default());
    }
}
