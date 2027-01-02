//! The `browser` tool against a real headless browser and local pages.
//!
//! Runs the browser `ASSISTANT_TEST_BROWSER` names, else an installed one.
//! Without one the tests pass without checking anything, except in CI.
#![cfg(unix)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use assistant_browser::{Browsers, find_browser};
use assistant_core::types::browser::BrowserConfig;
use assistant_core::types::conversation::{ExecutionContext, Interface};
use assistant_core::{ToolHandler, ToolOutput};
use assistant_tool_executor::builtins::BrowserHandler;

struct Fixture {
    tool: BrowserHandler,
    conversation_id: Uuid,
    profiles: TempDir,
}

impl Fixture {
    fn new() -> Option<Self> {
        Self::with_config(&BrowserConfig::default())
    }

    fn with_config(config: &BrowserConfig) -> Option<Self> {
        let configured = std::env::var_os("ASSISTANT_TEST_BROWSER").map(PathBuf::from);
        let Some(executable) = find_browser(configured.as_deref()) else {
            assert!(
                std::env::var_os("CI").is_none(),
                "CI must have a browser for these tests"
            );
            eprintln!("skipped: no browser installed");
            return None;
        };
        Some(Self::with_browser(executable, config))
    }

    fn with_browser(executable: PathBuf, config: &BrowserConfig) -> Self {
        let profiles = tempfile::tempdir().unwrap();
        let browsers =
            Browsers::with_profiles_in(profiles.path().to_path_buf(), executable, config);
        Self {
            tool: BrowserHandler::new(browsers),
            conversation_id: Uuid::new_v4(),
            profiles,
        }
    }

    fn profile_count(&self) -> usize {
        std::fs::read_dir(self.profiles.path()).unwrap().count()
    }

    async fn run_in(&self, conversation_id: Uuid, operations: Value) -> ToolOutput {
        let ctx = ExecutionContext {
            conversation_id,
            agent_id: "default".to_string(),
            turn: 0,
            interface: Interface::Web,
            interactive: true,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        };
        let params = HashMap::from([("operations".to_string(), operations)]);
        self.tool.run(params, &ctx).await.unwrap()
    }

    async fn run(&self, operations: Value) -> ToolOutput {
        self.run_in(self.conversation_id, operations).await
    }

    async fn ok(&self, operations: Value) -> String {
        let output = self.run(operations).await;
        assert!(output.success, "{}", output.content);
        output.content
    }

    async fn fails(&self, operations: Value) -> String {
        let output = self.run(operations).await;
        assert!(!output.success, "{}", output.content);
        output.content
    }
}

async fn serve(server: &MockServer, at: &str, body: &str) {
    Mock::given(method("GET"))
        .and(path(at))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(body.as_bytes(), "text/html; charset=utf-8"),
        )
        .mount(server)
        .await;
}

/// The ref of the snapshot line that starts with `line`.
fn reference(snapshot: &str, line: &str) -> i64 {
    snapshot
        .lines()
        .map(|l| l.trim_start().trim_start_matches("- "))
        .find(|l| l.starts_with(line))
        .and_then(|l| l.split_once("[ref=")?.1.strip_suffix(']')?.parse().ok())
        .unwrap_or_else(|| panic!("no ref for {line:?} in:\n{snapshot}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn fills_in_a_form_and_waits_for_the_slow_answer() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<title>Order</title><form action=/done>
         <input name=who aria-label=Name value=old>
         <select name=size aria-label=Size><option value=s>Small<option value=l>Large</select>
         <input type=checkbox name=gift value=yes id=g><label for=g>Gift</label>
         <button>Send</button></form>",
    )
    .await;
    Mock::given(path("/done"))
        .and(query_param("who", "Ada Löve"))
        .and(query_param("size", "l"))
        .and(query_param("gift", "yes"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(800))
                .set_body_raw(
                    "<title>Thanks</title><h1>Order received</h1>".as_bytes(),
                    "text/html; charset=utf-8",
                ),
        )
        .mount(&server)
        .await;

    let page = f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    assert!(page.contains("Title: Order"), "{page}");
    let done = f
        .ok(json!([
            {"action": "type", "ref": reference(&page, "textbox \"Name\""), "element": "Name", "text": "Ada Löve"},
            {"action": "type", "ref": reference(&page, "combobox \"Size\""), "element": "Size", "text": "Large"},
            {"action": "click", "ref": reference(&page, "checkbox \"Gift\""), "element": "Gift"},
            {"action": "click", "ref": reference(&page, "button \"Send\""), "element": "Send"},
        ]))
        .await;
    assert!(done.contains("heading \"Order received\""), "{done}");

    let back = f.ok(json!([{"action": "back"}])).await;
    assert!(back.contains("Title: Order"), "{back}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_cannot_send_the_browser_to_a_private_address() {
    let Some(f) = Fixture::new() else { return };
    let (server, internal) = tokio::join!(MockServer::start(), MockServer::start());
    serve(&internal, "/secret", "<h1>Router admin</h1>").await;
    let target = format!("{}/secret", internal.uri());
    serve(
        &server,
        "/link",
        &format!("<a href='{target}'>Go</a><iframe src='{target}'></iframe>"),
    )
    .await;
    serve(
        &server,
        "/script",
        &format!("<h1>Hi</h1><script>setTimeout(() => location = '{target}', 50)</script>"),
    )
    .await;
    Mock::given(path("/redirect"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", target.as_str()))
        .mount(&server)
        .await;

    let url = |at: &str| format!("{}{at}", server.uri());
    let page = f.ok(json!([{"action": "open", "url": url("/link")}])).await;
    let go = reference(&page, "link \"Go\"");
    let clicked = f
        .ok(json!([{"action": "click", "ref": go, "element": "Go"}]))
        .await;
    let scripted = f
        .ok(json!([{"action": "open", "url": url("/script")}]))
        .await;
    let redirected = f
        .fails(json!([{"action": "open", "url": url("/redirect")}]))
        .await;
    for result in [&clicked, &scripted, &redirected] {
        assert!(result.contains("private network"), "{result}");
        assert!(!result.contains("Router admin"), "{result}");
    }
    assert_eq!(internal.received_requests().await.unwrap().len(), 0);

    let opened = f.ok(json!([{"action": "open", "url": target}])).await;
    assert!(opened.contains("Router admin"), "{opened}");
}

#[tokio::test(flavor = "multi_thread")]
async fn stops_at_the_first_failure_and_rejects_refs_that_do_not_fit() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<button onclick=\"this.after('pressed')\">Delete</button>",
    )
    .await;
    serve(&server, "/next", "<button>Delete</button>").await;

    let none = f
        .fails(json!([{"action": "click", "ref": 1, "element": "x"}]))
        .await;
    assert!(none.contains("No page is open"), "{none}");

    let page = f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    let delete = reference(&page, "button \"Delete\"");
    let mismatch = f
        .fails(json!([
            {"action": "click", "ref": delete, "element": "Cancel"},
            {"action": "click", "ref": delete, "element": "Delete"},
        ]))
        .await;
    assert!(
        mismatch.contains("is \"Delete\", not \"Cancel\""),
        "{mismatch}"
    );
    assert!(mismatch.contains("Skipped the 1 operation"), "{mismatch}");
    assert!(!mismatch.contains("pressed"), "{mismatch}");

    let stale = f
        .fails(json!([
            {"action": "open", "url": format!("{}/next", server.uri())},
            {"action": "click", "ref": delete, "element": "Delete"},
        ]))
        .await;
    assert!(stale.contains("Take a new snapshot"), "{stale}");
    for url in ["file:///etc/passwd", "chrome://version"] {
        let refused = f.fails(json!([{"action": "open", "url": url}])).await;
        assert!(refused.contains("Only http and https"), "{refused}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn new_tabs_and_dialogs_do_not_get_in_the_way() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<a href=/tab target=_blank>Docs</a>
         <button onclick=\"this.after(confirm('Really?') ? 'yes' : 'no thanks')\">Ask</button>
         <div style='position:relative'><button>Under</button>
         <div id=cover style='position:absolute;inset:0'></div></div>",
    )
    .await;
    serve(&server, "/tab", "<h1>In this tab</h1>").await;

    let page = f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    let covered = f
        .fails(json!([{"action": "click", "ref": reference(&page, "button \"Under\""), "element": "Under"}]))
        .await;
    assert!(covered.contains("covered by <div#cover>"), "{covered}");
    let asked = f
        .ok(json!([{"action": "click", "ref": reference(&page, "button \"Ask\""), "element": "Ask"}]))
        .await;
    assert!(
        asked.contains("confirm dialog, which was declined: \"Really?\""),
        "{asked}"
    );
    assert!(asked.contains("no thanks"), "{asked}");
    let tab = f
        .ok(json!([{"action": "click", "ref": reference(&page, "link \"Docs\""), "element": "Docs"}]))
        .await;
    assert!(tab.contains("In this tab"), "{tab}");
}

#[tokio::test(flavor = "multi_thread")]
async fn conversations_do_not_share_a_browser() {
    let config = BrowserConfig {
        max_sessions: 2,
        ..Default::default()
    };
    let Some(f) = Fixture::with_config(&config) else {
        return;
    };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<script>document.write(document.cookie || 'no cookie'); document.cookie = 'seen=1'</script>",
    )
    .await;
    let open = || json!([{"action": "open", "url": server.uri()}]);
    let [a, b, c] = [(); 3].map(|()| Uuid::new_v4());

    f.run_in(a, open()).await;
    let again = f
        .run_in(
            a,
            json!([{"action": "open", "url": server.uri()}, {"action": "screenshot"}]),
        )
        .await;
    assert!(again.attachments[0].data.starts_with(b"\x89PNG"));
    assert!(
        again.content.contains("seen=1"),
        "the page follows a screenshot too: {}",
        again.content
    );
    let seen = f.run_in(a, json!([{"action": "snapshot"}])).await.content;
    assert!(seen.contains("seen=1"), "{seen}");
    let other = f.run_in(b, open()).await.content;
    assert!(other.contains("no cookie"), "{other}");

    let full = f.run_in(c, open()).await;
    assert!(
        full.content.contains("All 2 browsers are in use"),
        "{}",
        full.content
    );
    f.run_in(a, json!([{"action": "close"}])).await;
    let free = f.run_in(c, open()).await;
    assert!(free.success, "{}", free.content);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unused_browser_is_closed() {
    let config = BrowserConfig {
        idle_timeout_secs: 1,
        ..Default::default()
    };
    let Some(f) = Fixture::with_config(&config) else {
        return;
    };
    let server = MockServer::start().await;
    serve(&server, "/", "<h1>Hi</h1>").await;
    f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    assert_eq!(f.profile_count(), 1);

    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while f.profile_count() > 0 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the browser or its profile is still there"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let gone = f.fails(json!([{"action": "snapshot"}])).await;
    assert!(gone.contains("No page is open"), "{gone}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_that_does_not_start_says_why() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("browser");
    std::fs::write(
        &broken,
        "#!/bin/sh\necho 'No usable sandbox!' >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&broken, std::fs::Permissions::from_mode(0o755)).unwrap();
    let f = Fixture::with_browser(broken, &BrowserConfig::default());

    let error = f
        .fails(json!([{"action": "open", "url": "https://example.com"}]))
        .await;
    assert!(error.contains("did not start"), "{error}");
    assert!(error.contains("No usable sandbox!"), "{error}");
}
