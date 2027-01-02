//! Tool-permission pipeline.
//!
//! Every tool call is evaluated before it runs:
//!
//! 1. [`StaticRules`] — deny / ask / allow rules, workspace confinement and
//!    built-in hard-deny lists. Deny always wins and never reaches a model.
//! 2. Optionally the calling user's saved rules ([`UserRuleSource`]), woven
//!    between the static stages: a saved deny applies before configured ask
//!    rules, a saved allow only after them. Saved rules never outrank
//!    operator configuration.
//! 3. The setting of an MCP tool ([`McpPolicy`]), woven into the same order:
//!    a block right after static deny, an ask and an allow right after the
//!    configured rule of the same kind. A tool bridged from an MCP server
//!    never reaches the next two steps undecided.
//! 4. An optional decision model (any [`ToolDecider`]) for calls to other
//!    tools that the rules leave undecided.
//! 5. Fallback: the runtime asks a human (interactive turns) or denies.
//!
//! [`PermissionPolicy::evaluate`] runs steps 1–4 and reports an [`Outcome`];
//! step 5 lives in the runtime because it needs the confirmation callback.

mod path;
mod policy;
mod rule;
mod static_rules;
mod suggest;

use async_trait::async_trait;
use serde_json::Value;

use crate::identity::UserId;
use crate::integrations::ToolPolicy;
use crate::types::conversation::ExecutionContext;

pub use path::{
    PathOutsideRoots, SymlinkBudgetExhausted, WorkspaceRoots, glob_literal_dir, resolve_real_path,
};
pub use policy::PermissionPolicy;
pub use rule::{Rule, wildcard_match};
pub use static_rules::StaticRules;
pub use suggest::suggest_rule;

/// Everything a decider may look at for one tool call.
#[derive(Debug, Clone, Copy)]
pub struct PermissionRequest<'a> {
    pub tool_name: &'a str,
    pub params: &'a Value,
    pub ctx: &'a ExecutionContext,
    /// `ToolHandler::requires_confirmation` of the target tool.
    pub requires_confirmation: bool,
    /// `ToolHandler::mcp_policy` of the target tool: `None` for a tool that is
    /// not bridged from an MCP server.
    pub mcp: Option<McpPolicy>,
    /// The user's task text for this turn, when known.
    pub task_context: Option<&'a str>,
}

/// An MCP tool's setting, as the pipeline judges it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpPolicy {
    Allow,
    Ask,
    Block,
    /// No setting. `read_only` is the server's own mark.
    Unset {
        read_only: bool,
    },
}

impl McpPolicy {
    pub fn new(setting: Option<ToolPolicy>, read_only: bool) -> Self {
        match setting {
            Some(ToolPolicy::Allow) => Self::Allow,
            Some(ToolPolicy::Ask) => Self::Ask,
            Some(ToolPolicy::Block) => Self::Block,
            None => Self::Unset { read_only },
        }
    }
}

/// A single decider's verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Deny,
    /// A human must decide.
    Ask,
    /// No opinion; the next stage decides.
    Abstain,
}

/// A verdict plus the audit trail for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub verdict: Verdict,
    /// Which decider produced this (`"static-rules"`, `"decision-model"`, ...).
    pub decider: &'static str,
    /// The matched rule text or model id.
    pub rule: Option<String>,
    pub confidence: Option<f32>,
    /// Human-readable reason; returned to the LLM on denial.
    pub reason: String,
}

impl Decision {
    pub fn new(verdict: Verdict, decider: &'static str, reason: impl Into<String>) -> Self {
        Self {
            verdict,
            decider,
            rule: None,
            confidence: None,
            reason: reason.into(),
        }
    }

    pub fn with_rule(mut self, rule: impl Into<String>) -> Self {
        self.rule = Some(rule.into());
        self
    }

    pub fn with_confidence(mut self, confidence: f32) -> Self {
        self.confidence = Some(confidence);
        self
    }
}

/// Final pipeline outcome for one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Allow,
    Deny,
    /// Undecided: interactive turns defer to a human, others are denied.
    Ask,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Allow => "allow",
            Outcome::Deny => "deny",
            Outcome::Ask => "ask",
        }
    }
}

/// The pipeline result: the outcome and the decision that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub outcome: Outcome,
    pub decision: Decision,
    /// Whether an `Ask` may offer "always" answers. `false` when a configured
    /// ask rule produced it: that rule means a human decides every time.
    /// Only meaningful for [`Outcome::Ask`].
    pub offers_always: bool,
}

impl Resolution {
    /// Map a decider's verdict to an outcome; no opinion means a human decides.
    pub fn from_decision(decision: Decision) -> Self {
        let outcome = match decision.verdict {
            Verdict::Allow => Outcome::Allow,
            Verdict::Deny => Outcome::Deny,
            Verdict::Ask | Verdict::Abstain => Outcome::Ask,
        };
        Self {
            outcome,
            decision,
            offers_always: true,
        }
    }

    /// Withhold the "always" answers: the call needs a human every time.
    pub fn without_always(mut self) -> Self {
        self.offers_always = false;
        self
    }

    /// Why the call must not run when no human can be asked, or `None` when
    /// it is allowed. The text goes back to the caller in place of a result.
    pub fn refusal(&self, tool_name: &str) -> Option<String> {
        match self.outcome {
            Outcome::Allow => None,
            Outcome::Deny => Some(format!(
                "Permission denied for '{tool_name}': {}",
                self.decision.reason
            )),
            Outcome::Ask => {
                // No rule can allow a call that needs a person every time.
                let hint = if self.offers_always {
                    " Ask the owner to add an allow rule for this call."
                } else {
                    ""
                };
                Some(format!(
                    "Permission denied for '{tool_name}': approval is required but this turn \
                     cannot prompt a user ({}).{hint}",
                    self.decision.reason
                ))
            }
        }
    }
}

/// One user's saved rules for the space the policy runs in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UserRules {
    pub allow: Vec<Rule>,
    pub deny: Vec<Rule>,
}

/// Where a [`PermissionPolicy`] reads the calling user's saved rules from.
///
/// The runtime implements it over the space's rule store. A lookup that fails
/// returns no rules, so a storage fault cannot grant anything.
#[async_trait]
pub trait UserRuleSource: Send + Sync {
    async fn rules_for(&self, user_id: &UserId) -> UserRules;
}

/// One stage of the pipeline.
#[async_trait]
pub trait ToolDecider: Send + Sync {
    async fn decide(&self, req: &PermissionRequest<'_>) -> Decision;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolution(verdict: Verdict) -> Resolution {
        Resolution::from_decision(Decision::new(verdict, "static-rules", "because"))
    }

    #[test]
    fn a_call_only_a_person_can_allow_is_not_said_to_need_a_rule() {
        let message = resolution(Verdict::Ask)
            .without_always()
            .refusal("bash")
            .unwrap();
        assert!(!message.contains("allow rule"), "{message}");
    }

    #[test]
    fn allowed_calls_have_no_refusal() {
        assert_eq!(resolution(Verdict::Allow).refusal("bash"), None);
    }

    #[test]
    fn denied_calls_name_the_tool_and_reason() {
        let message = resolution(Verdict::Deny).refusal("bash").unwrap();
        assert_eq!(message, "Permission denied for 'bash': because");
    }

    #[test]
    fn undecided_calls_are_refused_when_nobody_can_be_asked() {
        for verdict in [Verdict::Ask, Verdict::Abstain] {
            let message = resolution(verdict).refusal("bash").unwrap();
            assert!(
                message.contains("approval is required but this turn cannot prompt a user")
                    && message.contains("because"),
                "{message}"
            );
        }
    }
}
