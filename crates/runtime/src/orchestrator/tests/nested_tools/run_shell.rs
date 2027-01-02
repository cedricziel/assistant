//! What a turn gives `run-shell`: the names in its description, and the caller.

use assistant_core::CodeOutcome;
use assistant_test_support::ScriptedCodeSandbox;

use super::*;

/// A turn whose model calls `run-shell`, over a sandbox that runs nothing.
fn running_shell(setup: Setup) -> (Setup, Arc<ScriptedCodeSandbox>) {
    let sandbox = Arc::new(
        ScriptedCodeSandbox::new()
            .with_shell()
            .with_outcome(CodeOutcome::default()),
    );
    let seam: Arc<dyn CodeSandbox> = sandbox.clone();
    let setup = Setup {
        calls: "run-shell",
        sandbox: Some(seam),
        ..setup
    };
    (setup, sandbox)
}

impl Stage {
    /// `run-shell`'s description, as the model was sent it.
    async fn run_shell_description(&self) -> String {
        let requests = self.server.received_requests().await.unwrap();
        let body: Value = requests[0].body_json().unwrap();
        let tools = body["tools"].as_array().expect("tools");
        let run_shell = tools
            .iter()
            .find(|tool| tool["function"]["name"] == "run-shell")
            .expect("run-shell is offered");
        run_shell["function"]["description"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

async fn run(turn: Turn, setup: &Setup) -> Stage {
    let stage = Stage::new(setup, json!({"command": "true"}), |o| o).await;
    stage.run(turn).await;
    stage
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

#[tokio::test]
async fn the_shell_gets_the_turns_caller_with_the_tools_listed_as_commands() {
    for turn in EVERY_TURN {
        let (setup, sandbox) = running_shell(Setup {
            targets: vec![Target::new("nested-echo")],
            ..Default::default()
        });

        let stage = run(turn, &setup).await;

        let callers = sandbox.tool_callers();
        let caller = callers.first().and_then(Option::as_ref).expect("a caller");
        let tools: Vec<String> = caller.tools().into_iter().map(|t| t.code_name).collect();
        let description = stage.run_shell_description().await;
        assert!(description.contains("`tools.<name>"), "{description}");
        let mut listed = listed(&description);
        listed.sort_unstable();
        assert_eq!(listed, tools, "{turn:?}: {description}");
        // Neither runner of code is a command.
        for name in ["run_code", "run_shell"] {
            assert!(
                !tools.iter().any(|tool| tool == name),
                "{turn:?}: {tools:?}"
            );
        }
    }
}

#[tokio::test]
async fn no_command_is_listed_when_nothing_is_callable() {
    let (setup, _) = running_shell(Setup {
        targets: vec![Target::new("nested-echo")],
        allowed_tools: vec!["run-shell".into()],
        ..Default::default()
    });

    let stage = run(Turn::SubagentProcess, &setup).await;

    let description = stage.run_shell_description().await;
    assert!(!description.contains("tools.<name>"), "{description}");
}

#[tokio::test]
async fn a_long_list_of_commands_is_cut_and_says_how_much_is_left() {
    let targets: Vec<Arc<Target>> = (0..200)
        .map(|i| {
            let name = format!("mcp__a_server_with_a_long_name__and_a_tool_{i:03}");
            Target::new(name.leak())
        })
        .collect();
    let (setup, _) = running_shell(Setup {
        targets,
        ..Default::default()
    });

    let stage = run(Turn::Messenger, &setup).await;

    let description = stage.run_shell_description().await;
    assert!(description.chars().count() <= 1024, "{description}");
    let listed = listed(&description);
    let left = 200 - listed.iter().filter(|n| n.starts_with("mcp__")).count();
    assert!(left < 200, "some are listed: {description}");
    assert!(
        description.contains(&format!("{left} more")),
        "{description}"
    );
}
