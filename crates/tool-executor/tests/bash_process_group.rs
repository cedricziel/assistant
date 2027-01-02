//! What a `bash` call leaves running once it is over.

#![cfg(unix)]

use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use assistant_core::types::conversation::{ExecutionContext, Interface};
use assistant_core::{ToolHandler, ToolOutput};
use assistant_tool_executor::builtins::bash::BashHandler;
use serde_json::json;
use tempfile::TempDir;

/// Set for the copy of this test binary that stands in for the server.
const SERVER_COMMAND: &str = "ASSISTANT_TEST_SERVER_COMMAND";

/// Runs `command` as the `bash` tool does for a turn.
async fn bash(command: &str, timeout_secs: u64) -> ToolOutput {
    let params = HashMap::from([
        ("command".to_string(), json!(command)),
        ("timeout_secs".to_string(), json!(timeout_secs)),
    ]);
    let ctx = ExecutionContext {
        conversation_id: uuid::Uuid::new_v4(),
        agent_id: "default".into(),
        turn: 0,
        interface: Interface::Cli,
        interactive: false,
        run_id: None,
        allowed_tools: None,
        depth: 0,
        user_id: None,
        org_id: None,
        space_id: None,
    };
    BashHandler::new().run(params, &ctx).await.unwrap()
}

/// A command with a child of its own, which writes its pid to `pidfile` and
/// then stays alive.
fn command_with_a_child(pidfile: &Path) -> String {
    format!(
        "sh -c 'echo $$ > \"$0\"; exec sleep 60' '{}'; true",
        pidfile.display()
    )
}

/// The pid in `pidfile`, once it is there.
async fn written(pidfile: &Path) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(pid) = std::fs::read_to_string(pidfile).map(|text| text.trim().parse())
            && let Ok(pid) = pid
        {
            return pid;
        }
        assert!(Instant::now() < deadline, "the command wrote no pid");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Whether `pid` is a process that has not exited.
fn is_running(pid: u32) -> bool {
    let ps = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let state = String::from_utf8_lossy(&ps.stdout);
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

async fn assert_exits(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while is_running(pid) {
        if Instant::now() > deadline {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
            panic!("the command's child {pid} is still running");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A copy of this test binary running `command` through the `bash` tool.
fn server_running(command: &str, stdin: Stdio) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_server_process", "--ignored"])
        .env(SERVER_COMMAND, command)
        .stdin(stdin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[tokio::test]
#[ignore = "not a test: the server process that other tests start"]
async fn the_server_process() {
    if let Ok(command) = std::env::var(SERVER_COMMAND) {
        bash(&command, 60).await;
    }
}

#[tokio::test]
async fn a_timed_out_command_takes_its_children_with_it() {
    let dir = TempDir::new().unwrap();
    let pidfile = dir.path().join("pid");

    let out = bash(&command_with_a_child(&pidfile), 3).await;

    assert!(out.content.contains("timed out"), "{}", out.content);
    assert_exits(written(&pidfile).await).await;
}

#[tokio::test]
async fn a_dropped_call_takes_its_children_with_it() {
    let dir = TempDir::new().unwrap();
    let pidfile = dir.path().join("pid");
    let command = command_with_a_child(&pidfile);

    // A cancelled turn or a stopped workflow step drops the call.
    let pid = tokio::select! {
        out = bash(&command, 60) => panic!("the call ended by itself: {}", out.content),
        pid = written(&pidfile) => pid,
    };

    assert_exits(pid).await;
}

#[tokio::test]
async fn a_command_does_not_outlive_the_server() {
    let dir = TempDir::new().unwrap();
    let pidfile = dir.path().join("pid");
    let mut server = server_running(&command_with_a_child(&pidfile), Stdio::null());
    let pid = written(&pidfile).await;

    // SIGKILL: nothing in the server gets to clean up.
    server.kill().unwrap();
    server.wait().unwrap();

    assert_exits(pid).await;
}

#[tokio::test]
async fn work_left_in_the_background_outlives_a_call_that_completes() {
    let dir = TempDir::new().unwrap();
    let done = dir.path().join("done");
    let command = format!(
        "(sleep 1; echo 1 > '{}') > /dev/null 2>&1 &",
        done.display()
    );

    let out = bash(&command, 30).await;

    assert!(out.success, "{}", out.content);
    written(&done).await;
}

#[tokio::test]
async fn a_command_does_not_read_the_servers_input() {
    let dir = TempDir::new().unwrap();
    let read = dir.path().join("read");
    let mut server = server_running(&format!("cat > '{}'", read.display()), Stdio::piped());
    server
        .stdin
        .take()
        .unwrap()
        .write_all(b"meant for the server\n")
        .unwrap();

    assert!(server.wait().unwrap().success());

    assert_eq!(std::fs::read_to_string(&read).unwrap(), "");
}
