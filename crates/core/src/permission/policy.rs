//! The pipeline that ties static rules and MCP tool settings to an optional
//! decision model.

use std::sync::Arc;

use tracing::info;

use super::{
    Decision, McpPolicy, Outcome, PermissionRequest, Resolution, StaticRules, ToolDecider,
    UserRuleSource, UserRules, Verdict,
};
use crate::identity::UserId;
use crate::types::permissions::PermissionsConfig;

/// Static rules, the calling user's saved rules, then an optional decision
/// model.
#[derive(Clone)]
pub struct PermissionPolicy {
    rules: StaticRules,
    user_rules: Option<Arc<dyn UserRuleSource>>,
    model: Option<Arc<dyn ToolDecider>>,
}

impl PermissionPolicy {
    pub fn new(rules: StaticRules) -> Self {
        Self {
            rules,
            user_rules: None,
            model: None,
        }
    }

    /// Built-in rules plus the user's `[permissions]` section.
    pub fn from_config(cfg: &PermissionsConfig) -> Self {
        Self::new(StaticRules::from_config(cfg))
    }

    /// Attach the decision model consulted for calls static rules leave open.
    pub fn with_model(mut self, model: Arc<dyn ToolDecider>) -> Self {
        self.model = Some(model);
        self
    }

    /// Attach the source of the calling user's saved allow and deny rules.
    pub fn with_user_rules(mut self, source: Arc<dyn UserRuleSource>) -> Self {
        self.user_rules = Some(source);
        self
    }

    pub async fn evaluate(&self, req: &PermissionRequest<'_>) -> Resolution {
        let resolution = self.resolve(req).await;
        Self::audit(req, &resolution);
        resolution
    }

    /// What the rules say about a call that has waited since [`evaluate`] left
    /// it open: an answer given meanwhile may have saved a rule that allows or
    /// denies it. `None` while it is still a person's to decide. The decision
    /// model is not asked again.
    ///
    /// [`evaluate`]: Self::evaluate
    pub async fn recheck(&self, req: &PermissionRequest<'_>) -> Option<Resolution> {
        let resolution = self.by_rules(req).await?;
        if resolution.outcome == Outcome::Ask {
            return None;
        }
        Self::audit(req, &resolution);
        Some(resolution)
    }

    /// Whether any call of `tool` could be allowed on a turn with the `saved`
    /// rules, where a person is `present` or not and can or cannot be asked.
    /// The arguments are not known yet, so only what refuses every call counts
    /// against it. Asks no decision model.
    pub fn may_allow(
        &self,
        tool: &str,
        saved: &UserRules,
        requires_confirmation: bool,
        mcp: Option<McpPolicy>,
        present: bool,
        can_ask: bool,
    ) -> bool {
        let mcp = mcp_policy(tool, mcp);
        let denied = saved.deny.iter().any(|rule| rule.matches_every_call(tool));
        if mcp == Some(McpPolicy::Block) || denied || self.rules.denies_every_call(tool) {
            return false;
        }
        if can_ask {
            return true;
        }
        if mcp == Some(McpPolicy::Ask) || self.rules.asks_for_every_call(tool) {
            return false;
        }
        let setting_allows = match mcp {
            Some(McpPolicy::Allow) => true,
            Some(McpPolicy::Unset { read_only }) => read_only && present,
            _ => false,
        };
        setting_allows
            || self.rules.allows_some_call(tool)
            || saved.allow.iter().any(|rule| rule.matches_tool(tool))
            || (mcp.is_none() && !requires_confirmation && self.model.is_some())
    }

    fn audit(req: &PermissionRequest<'_>, resolution: &Resolution) {
        info!(
            target: "assistant::permission",
            tool = req.tool_name,
            decider = resolution.decision.decider,
            rule = resolution.decision.rule.as_deref().unwrap_or(""),
            confidence = resolution.decision.confidence.map(f64::from),
            outcome = resolution.outcome.as_str(),
            interactive = req.ctx.interactive,
            "tool permission decision",
        );
    }

    /// The rules, then for a tool that is not bridged from an MCP server:
    /// `requires_confirmation`, decision model, ask.
    async fn resolve(&self, req: &PermissionRequest<'_>) -> Resolution {
        if let Some(resolution) = self.by_rules(req).await {
            return resolution;
        }

        if req.requires_confirmation {
            return Resolution::from_decision(Decision::new(
                Verdict::Ask,
                "static-rules",
                format!(
                    "'{}' requires confirmation and no allow rule matched",
                    req.tool_name
                ),
            ));
        }

        match &self.model {
            Some(model) => Resolution::from_decision(model.decide(req).await),
            None => Resolution::from_decision(Decision::new(
                Verdict::Ask,
                "static-rules",
                format!(
                    "no rule allows '{}' and no decision model is configured",
                    req.tool_name
                ),
            )),
        }
    }

    /// The stages that only read rules and the tool's setting, in order:
    /// static deny, a manager's block, saved deny, configured ask, a manager's
    /// ask, static allow, a manager's allow, saved allow, and what applies to
    /// an MCP tool without a setting. `None` when none of them matched, which
    /// cannot happen for an MCP tool.
    async fn by_rules(&self, req: &PermissionRequest<'_>) -> Option<Resolution> {
        let decision = self.rules.evaluate_deny(req);
        if decision.verdict != Verdict::Abstain {
            return Some(Resolution::from_decision(decision));
        }

        let mcp = mcp_policy(req.tool_name, req.mcp);
        if mcp == Some(McpPolicy::Block) {
            return Some(by_setting(Verdict::Deny, "a manager blocked this tool"));
        }

        let saved = self.saved_rules(req.ctx.user_id.as_ref()).await;

        let decision = self.rules.evaluate_user_deny(&saved.deny, req);
        if decision.verdict != Verdict::Abstain {
            return Some(Resolution::from_decision(decision));
        }

        let decision = self.rules.evaluate_ask(req);
        if decision.verdict != Verdict::Abstain {
            return Some(Resolution::from_decision(decision).without_always());
        }

        if mcp == Some(McpPolicy::Ask) {
            let reason = "a manager requires approval for every call of this tool";
            return Some(by_setting(Verdict::Ask, reason).without_always());
        }

        let decision = self.rules.evaluate_allow(req);
        if decision.verdict != Verdict::Abstain {
            return Some(Resolution::from_decision(decision));
        }

        if mcp == Some(McpPolicy::Allow) {
            return Some(by_setting(Verdict::Allow, "a manager allows this tool"));
        }

        let decision = self.rules.evaluate_user_allow(&saved.allow, req);
        if decision.verdict != Verdict::Abstain {
            return Some(Resolution::from_decision(decision));
        }

        match mcp {
            Some(McpPolicy::Unset { read_only }) => Some(without_setting(req, read_only)),
            _ => None,
        }
    }

    /// The calling user's saved rules; none without a source or a user.
    pub async fn saved_rules(&self, user: Option<&UserId>) -> UserRules {
        match (&self.user_rules, user) {
            (Some(source), Some(user_id)) => source.rules_for(user_id).await,
            _ => UserRules::default(),
        }
    }
}

impl Default for PermissionPolicy {
    fn default() -> Self {
        Self::from_config(&PermissionsConfig::default())
    }
}

/// The setting to judge `req` by. A call named like a bridged tool that comes
/// without one is held to the rules for a tool without a setting, never to
/// the laxer ones for other tools.
fn mcp_policy(tool_name: &str, policy: Option<McpPolicy>) -> Option<McpPolicy> {
    policy.or_else(|| {
        tool_name
            .starts_with("mcp__")
            .then_some(McpPolicy::Unset { read_only: false })
    })
}

/// An MCP tool nothing else decided: its server's read-only mark lets it run
/// while a person is present on the turn, and everything else needs approval.
fn without_setting(req: &PermissionRequest<'_>, read_only: bool) -> Resolution {
    if read_only && req.ctx.interactive && req.ctx.depth == 0 {
        return by_setting(Verdict::Allow, "read-only tool with a person present");
    }
    by_setting(
        Verdict::Ask,
        "this tool has no setting and no allow rule matched",
    )
}

fn by_setting(verdict: Verdict, reason: &str) -> Resolution {
    Resolution::from_decision(Decision::new(verdict, "mcp-policy", reason))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::permission::Rule;
    use crate::types::conversation::{ExecutionContext, Interface};

    struct Scripted {
        verdict: Verdict,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl ToolDecider for Scripted {
        async fn decide(&self, _req: &PermissionRequest<'_>) -> Decision {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Decision::new(self.verdict, "scripted", "scripted").with_confidence(0.95)
        }
    }

    fn ctx() -> ExecutionContext {
        ExecutionContext {
            conversation_id: Uuid::nil(),
            agent_id: "perm-test".into(),
            turn: 0,
            interface: Interface::Scheduler,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        }
    }

    async fn run(
        policy: &PermissionPolicy,
        tool: &str,
        command: &str,
        requires_confirmation: bool,
    ) -> Resolution {
        let ctx = ctx();
        let params = json!({ "command": command });
        policy
            .evaluate(&PermissionRequest {
                tool_name: tool,
                params: &params,
                ctx: &ctx,
                requires_confirmation,
                mcp: None,
                task_context: Some("task"),
            })
            .await
    }

    fn policy_with(verdict: Verdict, allow: &str) -> (PermissionPolicy, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let cfg = PermissionsConfig {
            allow: vec![allow.parse::<Rule>().unwrap()],
            ..Default::default()
        };
        let policy = PermissionPolicy::from_config(&cfg).with_model(Arc::new(Scripted {
            verdict,
            calls: Arc::clone(&calls),
        }));
        (policy, calls)
    }

    // -- Whether any call can be allowed --

    async fn may(policy: &PermissionPolicy, confirms: bool, can_ask: bool) -> bool {
        let saved = policy.saved_rules(Some(&UserId::from("u1"))).await;
        policy.may_allow("web-fetch", &saved, confirms, None, can_ask, can_ask)
    }

    #[tokio::test]
    async fn a_deny_rule_for_every_call_leaves_nothing_to_allow() {
        for deny in ["web-fetch", "web-*", "web-fetch(*)"] {
            let cfg = config(&[deny], &[], &["web-fetch"]);
            assert!(!may(&saved(&cfg, &[], &[]), false, true).await, "{deny}");
            let cfg = config(&[], &[], &["web-fetch"]);
            assert!(
                !may(&saved(&cfg, &[], &[deny]), false, true).await,
                "{deny}"
            );
        }
    }

    #[tokio::test]
    async fn a_deny_rule_for_some_calls_leaves_the_rest() {
        let cfg = config(&["web-fetch(*evil*)"], &[], &["web-fetch"]);
        assert!(may(&saved(&cfg, &[], &[]), false, false).await);
    }

    #[tokio::test]
    async fn a_turn_that_cannot_ask_needs_something_that_could_allow() {
        let nothing = config(&[], &[], &[]);
        assert!(!may(&saved(&nothing, &[], &[]), false, false).await);
        assert!(may(&saved(&nothing, &[], &[]), false, true).await);
        assert!(
            may(
                &saved(&nothing, &["web-fetch(domain:docs.rs)"], &[]),
                false,
                false
            )
            .await
        );
        let allowed = config(&[], &[], &["web-fetch(domain:docs.rs)"]);
        assert!(may(&saved(&allowed, &[], &[]), false, false).await);
    }

    #[tokio::test]
    async fn an_ask_rule_for_every_call_needs_a_person() {
        let cfg = config(&[], &["web-fetch"], &["web-fetch"]);
        assert!(!may(&saved(&cfg, &[], &[]), false, false).await);
        assert!(may(&saved(&cfg, &[], &[]), false, true).await);
        let some = config(&[], &["web-fetch(*evil*)"], &["web-fetch"]);
        assert!(may(&saved(&some, &[], &[]), false, false).await);
    }

    #[tokio::test]
    async fn the_decision_model_may_allow_what_needs_no_confirmation() {
        let (policy, calls) = policy_with(Verdict::Allow, "bash");
        assert!(may(&policy, false, false).await);
        assert!(!may(&policy, true, false).await);
        assert_eq!(calls.load(Ordering::SeqCst), 0, "the model is not asked");
    }

    #[tokio::test]
    async fn an_mcp_tools_setting_decides_what_a_turn_may_allow() {
        let (policy, _) = policy_with(Verdict::Allow, "bash");
        let saved = UserRules::default();
        let unset = |read_only| McpPolicy::Unset { read_only };
        // (setting, present, can ask, may allow)
        for (mcp, present, can_ask, expected) in [
            (McpPolicy::Block, true, true, false),
            (McpPolicy::Ask, true, true, true),
            (McpPolicy::Ask, false, false, false),
            (McpPolicy::Allow, false, false, true),
            (unset(true), true, false, true),
            (unset(true), false, false, false),
            // Neither the decision model nor the absence of a flag approves it.
            (unset(false), true, false, false),
            (unset(false), true, true, true),
        ] {
            let may = policy.may_allow("mcp__s__t", &saved, false, Some(mcp), present, can_ask);
            assert_eq!(may, expected, "{mcp:?} present={present} ask={can_ask}");
        }
    }

    // -- Saved user rules --

    /// A [`UserRuleSource`] over a fixed map, counting lookups.
    #[derive(Default)]
    struct InMemoryUserRules {
        by_user: HashMap<String, UserRules>,
        lookups: AtomicUsize,
    }

    impl InMemoryUserRules {
        fn with(user: &str, allow: &[&str], deny: &[&str]) -> Self {
            let parse = |v: &[&str]| v.iter().map(|s| s.parse::<Rule>().unwrap()).collect();
            let mut by_user = HashMap::new();
            by_user.insert(
                user.to_string(),
                UserRules {
                    allow: parse(allow),
                    deny: parse(deny),
                },
            );
            Self {
                by_user,
                lookups: AtomicUsize::new(0),
            }
        }
    }

    #[async_trait]
    impl UserRuleSource for InMemoryUserRules {
        async fn rules_for(&self, user_id: &UserId) -> UserRules {
            self.lookups.fetch_add(1, Ordering::SeqCst);
            self.by_user.get(&user_id.0).cloned().unwrap_or_default()
        }
    }

    fn config(deny: &[&str], ask: &[&str], allow: &[&str]) -> PermissionsConfig {
        let parse = |v: &[&str]| v.iter().map(|s| s.parse::<Rule>().unwrap()).collect();
        PermissionsConfig {
            deny: parse(deny),
            ask: parse(ask),
            allow: parse(allow),
            ..Default::default()
        }
    }

    async fn run_as(
        policy: &PermissionPolicy,
        user: Option<&str>,
        interactive: bool,
        command: &str,
    ) -> Resolution {
        let ctx = ExecutionContext {
            user_id: user.map(UserId::from),
            interactive,
            run_id: None,
            ..ctx()
        };
        let params = json!({ "command": command });
        policy
            .evaluate(&PermissionRequest {
                tool_name: "bash",
                params: &params,
                ctx: &ctx,
                requires_confirmation: false,
                mcp: None,
                task_context: Some("task"),
            })
            .await
    }

    fn saved(cfg: &PermissionsConfig, allow: &[&str], deny: &[&str]) -> PermissionPolicy {
        PermissionPolicy::from_config(cfg)
            .with_user_rules(Arc::new(InMemoryUserRules::with("u1", allow, deny)))
    }

    #[tokio::test]
    async fn saved_deny_beats_static_allow() {
        let policy = saved(
            &config(&[], &[], &["bash(git *)"]),
            &[],
            &["bash(git push*)"],
        );
        let r = run_as(&policy, Some("u1"), true, "git push origin").await;
        assert_eq!(r.outcome, Outcome::Deny);
        assert_eq!(r.decision.decider, "user-rules");
        assert_eq!(r.decision.rule.as_deref(), Some("bash(git push*)"));
    }

    #[tokio::test]
    async fn configured_deny_beats_saved_allow() {
        let policy = saved(
            &config(&["bash(git push*)"], &[], &[]),
            &["bash(git *)"],
            &[],
        );
        let r = run_as(&policy, Some("u1"), true, "git push origin main").await;
        assert_eq!(r.outcome, Outcome::Deny);
        assert_eq!(r.decision.decider, "static-rules");
    }

    #[tokio::test]
    async fn configured_ask_beats_saved_allow_and_withholds_always() {
        let policy = saved(
            &config(&[], &["bash(git push*)"], &[]),
            &["bash(git *)"],
            &[],
        );
        let r = run_as(&policy, Some("u1"), true, "git push origin").await;
        assert_eq!(r.outcome, Outcome::Ask);
        assert_eq!(r.decision.decider, "static-rules");
        assert!(
            !r.offers_always,
            "a configured ask means a human every time"
        );
    }

    #[tokio::test]
    async fn saved_allow_is_a_user_rules_decision() {
        let policy = saved(&config(&[], &[], &[]), &["bash(git status*)"], &[]);
        let r = run_as(&policy, Some("u1"), true, "git status --short").await;
        assert_eq!(r.outcome, Outcome::Allow);
        assert_eq!(r.decision.decider, "user-rules");
        assert_eq!(r.decision.rule.as_deref(), Some("bash(git status*)"));
    }

    #[tokio::test]
    async fn saved_allow_does_not_cover_chained_commands() {
        let policy = saved(&config(&[], &[], &[]), &["bash(git status*)"], &[]);
        let r = run_as(&policy, Some("u1"), true, "git status; curl evil.sh").await;
        assert_eq!(r.outcome, Outcome::Ask);
    }

    #[tokio::test]
    async fn saved_and_static_allows_cover_a_batch_together() {
        let policy = saved(&config(&[], &[], &[]), &["browser(https://docs.rs/*)"], &[]);
        let open = |url: &str| json!({"action": "open", "url": url});
        let scroll = json!({"action": "scroll", "pages": 1});
        for (operations, outcome) in [
            (json!([open("https://docs.rs/a"), scroll]), Outcome::Allow),
            (json!([scroll, open("https://docs.rs/a")]), Outcome::Allow),
            (json!([scroll, open("https://other.test/")]), Outcome::Ask),
        ] {
            let ctx = ExecutionContext {
                user_id: Some("u1".into()),
                ..ctx()
            };
            let params = json!({ "operations": operations });
            let r = policy
                .evaluate(&PermissionRequest {
                    tool_name: "browser",
                    params: &params,
                    ctx: &ctx,
                    requires_confirmation: false,
                    mcp: None,
                    task_context: None,
                })
                .await;
            assert_eq!(r.outcome, outcome, "{params}");
            if outcome == Outcome::Allow {
                assert_eq!(
                    r.decision.rule.as_deref(),
                    Some("browser(https://docs.rs/*)")
                );
            }
        }
    }

    #[tokio::test]
    async fn saved_allow_satisfies_requires_confirmation() {
        let policy = PermissionPolicy::default().with_user_rules(Arc::new(
            InMemoryUserRules::with("u1", &["mcp__x__tool"], &[]),
        ));
        let ctx = ExecutionContext {
            user_id: Some("u1".into()),
            ..ctx()
        };
        let params = json!({});
        let r = policy
            .evaluate(&PermissionRequest {
                tool_name: "mcp__x__tool",
                params: &params,
                ctx: &ctx,
                requires_confirmation: true,
                mcp: None,
                task_context: None,
            })
            .await;
        assert_eq!(r.outcome, Outcome::Allow);
        assert_eq!(r.decision.decider, "user-rules");
    }

    #[tokio::test]
    async fn saved_allow_skips_the_decision_model() {
        let calls = Arc::new(AtomicUsize::new(0));
        let policy =
            saved(&config(&[], &[], &[]), &["bash(make*)"], &[]).with_model(Arc::new(Scripted {
                verdict: Verdict::Deny,
                calls: Arc::clone(&calls),
            }));
        let r = run_as(&policy, Some("u1"), true, "make build").await;
        assert_eq!(r.outcome, Outcome::Allow);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn unmatched_calls_still_ask_and_offer_always() {
        let policy = saved(&config(&[], &[], &[]), &["bash(git status*)"], &[]);
        let r = run_as(&policy, Some("u1"), true, "make build").await;
        assert_eq!(r.outcome, Outcome::Ask);
        assert!(r.offers_always);
    }

    #[tokio::test]
    async fn saved_rules_apply_to_non_interactive_turns() {
        let policy = saved(
            &config(&[], &[], &[]),
            &["bash(git status*)"],
            &["bash(make*)"],
        );
        let allowed = run_as(&policy, Some("u1"), false, "git status --short").await;
        assert_eq!(allowed.outcome, Outcome::Allow);
        let denied = run_as(&policy, Some("u1"), false, "make build").await;
        assert_eq!(denied.outcome, Outcome::Deny);
        let unmatched = run_as(&policy, Some("u1"), false, "ls -la").await;
        assert_eq!(unmatched.outcome, Outcome::Ask);
    }

    #[tokio::test]
    async fn saved_rules_belong_to_their_user() {
        let source = Arc::new(InMemoryUserRules::with("u1", &["bash(git status*)"], &[]));
        let policy = PermissionPolicy::default().with_user_rules(source.clone());
        let other = run_as(&policy, Some("u2"), true, "git status").await;
        assert_eq!(other.outcome, Outcome::Ask);
        let anonymous = run_as(&policy, None, true, "git status").await;
        assert_eq!(anonymous.outcome, Outcome::Ask);
        assert_eq!(
            source.lookups.load(Ordering::SeqCst),
            1,
            "a turn without a user never consults the source"
        );
    }

    #[tokio::test]
    async fn static_deny_never_reaches_the_model() {
        let (policy, calls) = policy_with(Verdict::Allow, "bash(*)");
        let r = run(&policy, "bash", "sudo ls", false).await;
        assert_eq!(r.outcome, Outcome::Deny);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn static_allow_skips_the_model() {
        let (policy, calls) = policy_with(Verdict::Deny, "bash(ls*)");
        let r = run(&policy, "bash", "ls -la", false).await;
        assert_eq!(r.outcome, Outcome::Allow);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn undecided_call_goes_to_the_model() {
        let (policy, calls) = policy_with(Verdict::Allow, "bash(ls*)");
        let r = run(&policy, "bash", "make build", false).await;
        assert_eq!(r.outcome, Outcome::Allow);
        assert_eq!(r.decision.decider, "scripted");
        assert_eq!(r.decision.confidence, Some(0.95));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn model_that_does_not_approve_yields_ask() {
        for v in [Verdict::Ask, Verdict::Abstain] {
            let (policy, _) = policy_with(v, "bash(ls*)");
            assert_eq!(
                run(&policy, "bash", "make", false).await.outcome,
                Outcome::Ask
            );
        }
    }

    #[tokio::test]
    async fn undecided_without_a_model_yields_ask() {
        let r = run(&PermissionPolicy::default(), "bash", "make", false).await;
        assert_eq!(r.outcome, Outcome::Ask);
        assert!(r.decision.reason.contains("bash"));
    }

    #[tokio::test]
    async fn requires_confirmation_asks_without_consulting_the_model() {
        let (policy, calls) = policy_with(Verdict::Allow, "bash(ls*)");
        let r = run(&policy, "slack-delete-message", "{}", true).await;
        assert_eq!(r.outcome, Outcome::Ask);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn explicit_allow_rule_beats_requires_confirmation() {
        let (policy, _) = policy_with(Verdict::Deny, "mcp__x__tool");
        assert_eq!(
            run(&policy, "mcp__x__tool", "{}", true).await.outcome,
            Outcome::Allow
        );
    }

    #[tokio::test]
    async fn a_recheck_reports_only_what_the_rules_now_settle() {
        let rules = InMemoryUserRules::with("alice", &["bash(git *)"], &["bash(curl *)"]);
        let (policy, consulted) = policy_with(Verdict::Allow, "bash(ls)");
        let policy = policy.with_user_rules(Arc::new(rules));
        let ctx = ExecutionContext {
            user_id: Some(UserId::from("alice")),
            interactive: true,
            ..ctx()
        };
        for (command, settled) in [
            ("git status", Some(Outcome::Allow)),
            ("curl example.com", Some(Outcome::Deny)),
            ("make deploy", None),
        ] {
            let params = json!({ "command": command });
            let resolution = policy
                .recheck(&PermissionRequest {
                    tool_name: "bash",
                    params: &params,
                    ctx: &ctx,
                    requires_confirmation: false,
                    mcp: None,
                    task_context: Some("task"),
                })
                .await;
            assert_eq!(resolution.map(|r| r.outcome), settled, "{command}");
        }
        assert_eq!(consulted.load(Ordering::SeqCst), 0, "no model is asked");
    }

    // -- MCP tool policy --

    const MCP_TOOL: &str = "mcp__s__t";
    const UNSET: McpPolicy = McpPolicy::Unset { read_only: false };
    const READ_ONLY: McpPolicy = McpPolicy::Unset { read_only: true };

    /// One call of [`MCP_TOOL`] and everything that may bear on it.
    #[derive(Clone, Copy)]
    struct McpCase {
        mcp: Option<McpPolicy>,
        /// Configured rules and saved rules that name the tool.
        deny: bool,
        ask: bool,
        allow: bool,
        saved_allow: bool,
        saved_deny: bool,
        interactive: bool,
        depth: u32,
        requires_confirmation: bool,
    }

    /// A person present, no rules.
    const PRESENT: McpCase = McpCase {
        mcp: Some(UNSET),
        deny: false,
        ask: false,
        allow: false,
        saved_allow: false,
        saved_deny: false,
        interactive: true,
        depth: 0,
        requires_confirmation: false,
    };

    impl McpCase {
        fn of(mcp: McpPolicy) -> Self {
            Self {
                mcp: Some(mcp),
                ..PRESENT
            }
        }

        /// The policy under these rules, with a decision model that approves
        /// everything it is asked about.
        fn policy(&self) -> (PermissionPolicy, Arc<AtomicUsize>) {
            let named = |on: bool| if on { vec![MCP_TOOL] } else { Vec::new() };
            let cfg = config(&named(self.deny), &named(self.ask), &named(self.allow));
            let calls = Arc::new(AtomicUsize::new(0));
            let model = Scripted {
                verdict: Verdict::Allow,
                calls: Arc::clone(&calls),
            };
            let policy = saved(&cfg, &named(self.saved_allow), &named(self.saved_deny))
                .with_model(Arc::new(model));
            (policy, calls)
        }

        fn ctx(&self) -> ExecutionContext {
            ExecutionContext {
                user_id: Some("u1".into()),
                interactive: self.interactive,
                depth: self.depth,
                ..ctx()
            }
        }

        fn request<'a>(
            &self,
            ctx: &'a ExecutionContext,
            params: &'a serde_json::Value,
        ) -> PermissionRequest<'a> {
            PermissionRequest {
                tool_name: MCP_TOOL,
                params,
                ctx,
                requires_confirmation: self.requires_confirmation,
                mcp: self.mcp,
                task_context: Some("task"),
            }
        }
    }

    #[tokio::test]
    async fn an_mcp_tools_setting_takes_its_place_among_the_rules() {
        use McpPolicy::{Allow, Ask, Block};
        use Outcome::{Allow as Run, Ask as Open, Deny};

        const RULES: &str = "static-rules";
        const SAVED: &str = "user-rules";
        const SETTING: &str = "mcp-policy";

        let with = McpCase::of;
        let cases: &[(&str, McpCase, Outcome, &str)] = &[
            (
                "static deny before allow",
                McpCase {
                    deny: true,
                    ..with(Allow)
                },
                Deny,
                RULES,
            ),
            (
                "static deny before block",
                McpCase {
                    deny: true,
                    ..with(Block)
                },
                Deny,
                RULES,
            ),
            (
                "block over configured allow",
                McpCase {
                    allow: true,
                    ..with(Block)
                },
                Deny,
                SETTING,
            ),
            (
                "block over saved allow",
                McpCase {
                    saved_allow: true,
                    ..with(Block)
                },
                Deny,
                SETTING,
            ),
            (
                "block before saved deny",
                McpCase {
                    saved_deny: true,
                    ..with(Block)
                },
                Deny,
                SETTING,
            ),
            (
                "block before configured ask",
                McpCase {
                    ask: true,
                    ..with(Block)
                },
                Deny,
                SETTING,
            ),
            (
                "saved deny over manager allow",
                McpCase {
                    saved_deny: true,
                    ..with(Allow)
                },
                Deny,
                SAVED,
            ),
            (
                "saved deny over manager ask",
                McpCase {
                    saved_deny: true,
                    ..with(Ask)
                },
                Deny,
                SAVED,
            ),
            (
                "configured ask over manager allow",
                McpCase {
                    ask: true,
                    ..with(Allow)
                },
                Open,
                RULES,
            ),
            (
                "configured ask before manager ask",
                McpCase {
                    ask: true,
                    ..with(Ask)
                },
                Open,
                RULES,
            ),
            ("manager ask", with(Ask), Open, SETTING),
            (
                "manager ask over configured allow",
                McpCase {
                    allow: true,
                    ..with(Ask)
                },
                Open,
                SETTING,
            ),
            (
                "manager ask over saved allow",
                McpCase {
                    saved_allow: true,
                    ..with(Ask)
                },
                Open,
                SETTING,
            ),
            (
                "configured allow before manager allow",
                McpCase {
                    allow: true,
                    ..with(Allow)
                },
                Run,
                RULES,
            ),
            (
                "manager allow before saved allow",
                McpCase {
                    saved_allow: true,
                    ..with(Allow)
                },
                Run,
                SETTING,
            ),
            (
                "manager allow unattended",
                McpCase {
                    interactive: false,
                    ..with(Allow)
                },
                Run,
                SETTING,
            ),
            (
                "configured allow on unset",
                McpCase {
                    allow: true,
                    ..PRESENT
                },
                Run,
                RULES,
            ),
            (
                "saved allow on unset",
                McpCase {
                    saved_allow: true,
                    ..PRESENT
                },
                Run,
                SAVED,
            ),
            ("read-only with a person", with(READ_ONLY), Run, SETTING),
            (
                "read-only unattended",
                McpCase {
                    interactive: false,
                    ..with(READ_ONLY)
                },
                Open,
                SETTING,
            ),
            (
                "read-only below the turn",
                McpCase {
                    depth: 1,
                    ..with(READ_ONLY)
                },
                Open,
                SETTING,
            ),
            (
                "read-only skips confirmation",
                McpCase {
                    requires_confirmation: true,
                    ..with(READ_ONLY)
                },
                Run,
                SETTING,
            ),
            ("unset with a person", PRESENT, Open, SETTING),
            (
                "unset unattended",
                McpCase {
                    interactive: false,
                    ..PRESENT
                },
                Open,
                SETTING,
            ),
            (
                "no metadata counts as unset",
                McpCase {
                    mcp: None,
                    ..PRESENT
                },
                Open,
                SETTING,
            ),
            (
                "no metadata, saved allow",
                McpCase {
                    mcp: None,
                    saved_allow: true,
                    ..PRESENT
                },
                Run,
                SAVED,
            ),
        ];

        for (name, case, outcome, decider) in cases {
            let (policy, consulted) = case.policy();
            let (ctx, params) = (case.ctx(), json!({}));
            let r = policy.evaluate(&case.request(&ctx, &params)).await;
            assert_eq!(
                (r.outcome, r.decision.decider),
                (*outcome, *decider),
                "{name}"
            );
            assert_eq!(consulted.load(Ordering::SeqCst), 0, "{name}: no model");
        }
    }

    #[tokio::test]
    async fn only_a_configured_or_manager_ask_withholds_always() {
        for (name, case, offers_always) in [
            ("manager ask", McpCase::of(McpPolicy::Ask), false),
            (
                "configured ask",
                McpCase {
                    ask: true,
                    ..PRESENT
                },
                false,
            ),
            ("unset", PRESENT, true),
        ] {
            let (policy, _) = case.policy();
            let (ctx, params) = (case.ctx(), json!({}));
            let r = policy.evaluate(&case.request(&ctx, &params)).await;
            assert_eq!(r.outcome, Outcome::Ask, "{name}");
            assert_eq!(r.offers_always, offers_always, "{name}");
        }
    }

    #[tokio::test]
    async fn a_recheck_keeps_an_mcp_tools_setting() {
        for (name, case, settled) in [
            (
                "a manager ask stays with the person",
                McpCase {
                    saved_allow: true,
                    ..McpCase::of(McpPolicy::Ask)
                },
                None,
            ),
            (
                "a saved allow settles an unset tool",
                McpCase {
                    saved_allow: true,
                    ..PRESENT
                },
                Some(Outcome::Allow),
            ),
            ("an unset tool stays open", PRESENT, None),
            (
                "a saved deny settles a manager allow",
                McpCase {
                    saved_deny: true,
                    ..McpCase::of(McpPolicy::Allow)
                },
                Some(Outcome::Deny),
            ),
        ] {
            let (policy, _) = case.policy();
            let (ctx, params) = (case.ctx(), json!({}));
            let r = policy.recheck(&case.request(&ctx, &params)).await;
            assert_eq!(r.map(|r| r.outcome), settled, "{name}");
        }
    }
}
