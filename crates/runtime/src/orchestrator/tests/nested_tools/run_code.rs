//! What a turn gives `run-code`: the names in its description, and the caller.

use assistant_core::CodeOutcome;
use assistant_test_support::ScriptedCodeSandbox;

use super::*;

/// A turn whose model calls `run-code`, over a sandbox that runs nothing.
fn running_code(setup: Setup) -> (Setup, Arc<ScriptedCodeSandbox>) {
    let sandbox = Arc::new(ScriptedCodeSandbox::new().with_outcome(CodeOutcome::default()));
    let seam: Arc<dyn CodeSandbox> = sandbox.clone();
    let setup = Setup {
        calls: "run-code",
        sandbox: Some(seam),
        ..setup
    };
    (setup, sandbox)
}

impl Stage {
    /// `run-code`'s description, as the model was sent it.
    async fn run_code_description(&self) -> String {
        let requests = self.server.received_requests().await.unwrap();
        let body: Value = requests[0].body_json().unwrap();
        let tools = body["tools"].as_array().expect("tools");
        let run_code = tools
            .iter()
            .find(|tool| tool["function"]["name"] == "run-code")
            .expect("run-code is offered");
        run_code["function"]["description"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

/// The names a description lists.
fn listed(description: &str) -> Vec<&str> {
    let Some((_, names)) = description.split_once("if it fails: ") else {
        return Vec::new();
    };
    names
        .split_once('.')
        .expect("a list")
        .0
        .split(", ")
        .collect()
}

async fn description(turn: Turn, setup: &Setup) -> String {
    let stage = Stage::new(setup, json!({"code": "1"}), |orch| {
        orch.with_confirmation_callback(Arc::new(Asked::default()))
    })
    .await;
    stage.run(turn).await;
    stage.run_code_description().await
}

#[tokio::test]
async fn the_description_lists_what_the_turn_may_call() {
    for turn in EVERY_TURN {
        let targets = vec![
            Target::new("mcp__demo__search"),
            Target::new("nested-echo"),
            Target::new("nested-denied"),
            Target::with("nested-quiet", false, || ToolOutput::success("quiet")),
        ];
        let (setup, _) = running_code(Setup {
            deny: &["nested-denied"],
            targets,
            ..Default::default()
        });

        let description = description(turn, &setup).await;

        let listed = listed(&description);
        for name in ["nested_echo", "mcp__demo__search"] {
            assert!(listed.contains(&name), "{turn:?}: {name}: {listed:?}");
        }
        for name in ["nested_denied", "nested_quiet", "run_code", "probe_"] {
            assert!(!listed.contains(&name), "{turn:?}: {name}: {listed:?}");
        }
        let at = |name| listed.iter().position(|n| *n == name).unwrap();
        assert!(
            at("nested_echo") < at("mcp__demo__search"),
            "built-in tools come first: {listed:?}"
        );
        // A tool's own description stays out, whoever wrote it.
        assert!(!description.contains("a target"), "{description}");
    }
}

#[tokio::test]
async fn the_listing_follows_the_turns_allowed_tools() {
    let targets = vec![Target::new("nested-echo"), Target::new("nested-other")];
    let (setup, _) = running_code(Setup {
        targets,
        allowed_tools: vec!["run-code".into(), "nested-echo".into()],
        ..Default::default()
    });

    let description = description(Turn::SubagentProcess, &setup).await;

    assert_eq!(listed(&description), ["nested_echo"], "{description}");
}

#[tokio::test]
async fn an_unattended_turn_lists_only_what_a_rule_could_allow() {
    for (turn, expected) in [
        (Turn::Messenger, vec!["nested_echo"]),
        (Turn::Web, vec!["nested_echo", "nested_other"]),
    ] {
        let targets = vec![Target::new("nested-echo"), Target::new("nested-other")];
        let (setup, _) = running_code(Setup {
            allow: &["nested-echo"],
            targets,
            allowed_tools: Vec::new(),
            ..Default::default()
        });

        let description = description(turn, &setup).await;

        let mut ours = listed(&description);
        ours.retain(|name| name.starts_with("nested_"));
        assert_eq!(ours, expected, "{turn:?}: {description}");
    }
}

#[tokio::test]
async fn nothing_is_listed_when_nothing_is_callable() {
    let (setup, _) = running_code(Setup {
        targets: vec![Target::new("nested-echo")],
        allowed_tools: vec!["run-code".into()],
        ..Default::default()
    });

    let description = description(Turn::SubagentProcess, &setup).await;

    assert!(description.contains("or other tools"), "{description}");
    assert!(!description.contains("tools.<name>"), "{description}");
}

#[tokio::test]
async fn a_long_list_is_cut_and_says_how_much_is_left() {
    let targets: Vec<Arc<Target>> = (0..200)
        .map(|i| {
            let name = format!("mcp__a_server_with_a_long_name__and_a_tool_{i:03}");
            Target::new(name.leak())
        })
        .collect();
    let (setup, _) = running_code(Setup {
        targets,
        ..Default::default()
    });

    let description = description(Turn::Messenger, &setup).await;

    assert!(description.chars().count() <= 1024, "{description}");
    let listed = listed(&description);
    let left = 200 - listed.iter().filter(|n| n.starts_with("mcp__")).count();
    assert!(left < 200, "some are listed: {description}");
    assert!(
        description.contains(&format!("{left} more")),
        "{description}"
    );
}

#[tokio::test]
async fn the_sandbox_gets_the_turns_caller_with_the_tools_listed() {
    for turn in EVERY_TURN {
        let (setup, sandbox) = running_code(Setup {
            targets: vec![Target::new("nested-echo")],
            ..Default::default()
        });
        let stage = Stage::new(&setup, json!({"code": "1"}), |o| o).await;
        stage.run(turn).await;

        let callers = sandbox.tool_callers();
        let caller = callers.first().and_then(Option::as_ref).expect("a caller");
        let tools: Vec<String> = caller.tools().into_iter().map(|t| t.code_name).collect();
        let description = stage.run_code_description().await;
        let mut listed = listed(&description);
        listed.sort_unstable();
        assert_eq!(listed, tools, "{turn:?}: {description}");
    }
}

#[tokio::test]
async fn the_listing_follows_an_mcp_tools_setting() {
    for (turn, expected) in [
        (Turn::Messenger, vec!["mcp__demo__open"]),
        (
            Turn::Web,
            vec!["mcp__demo__gated", "mcp__demo__open", "mcp__demo__plain"],
        ),
    ] {
        let targets = vec![
            Target::mcp("mcp__demo__open", McpPolicy::Allow),
            Target::mcp("mcp__demo__gated", McpPolicy::Ask),
            Target::mcp("mcp__demo__gone", McpPolicy::Block),
            Target::mcp("mcp__demo__plain", McpPolicy::Unset { read_only: false }),
        ];
        let (setup, _) = running_code(Setup {
            // Rules that no setting gives way to.
            allow: &["mcp__demo__gated", "mcp__demo__gone"],
            targets,
            ..Default::default()
        });

        let description = description(turn, &setup).await;

        let mut ours = listed(&description);
        ours.retain(|name| name.starts_with("mcp__"));
        assert_eq!(ours, expected, "{turn:?}: {description}");
    }
}
