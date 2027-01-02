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

/// The page once it shows `text`. Scripts may take a while.
async fn page_with(f: &Fixture, text: &str) -> String {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let page = f.ok(json!([{"action": "snapshot"}])).await;
        if page.contains(text) {
            return page;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "no {text:?} in {page}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The ref of the snapshot line that starts with `line`.
fn reference(snapshot: &str, line: &str) -> i64 {
    snapshot
        .lines()
        .map(|l| l.trim_start().trim_start_matches("- "))
        .find(|l| l.starts_with(line))
        .and_then(|l| l.split_once("[ref=")?.1.split(']').next()?.parse().ok())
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

#[tokio::test(flavor = "multi_thread")]
async fn scripts_cannot_reach_private_services() {
    let Some(f) = Fixture::new() else { return };
    let (first, second) = tokio::join!(MockServer::start(), MockServer::start());
    for server in [&first, &second] {
        Mock::given(path("/data"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("access-control-allow-origin", "*")
                    .set_body_string("SECRET"),
            )
            .mount(server)
            .await;
    }
    let reads = |by: &str| {
        let address = first.address();
        format!(
            "<p id=out>waiting</p><script>
             new WebSocket('ws://{address}/socket?{by}');
             new Image().src = 'http://{address}/image?{by}';
             fetch('http://{address}/data?{by}').then(r => r.text()).catch(() => 'refused')
                 .then(text => {{ document.getElementById('out').textContent = 'got ' + text; }});
             </script>"
        )
    };
    serve(&first, "/", &reads("itself")).await;
    serve(&second, "/", &reads("other")).await;

    f.ok(json!([{"action": "open", "url": first.uri()}])).await;
    page_with(&f, "got SECRET").await;

    // Having opened the first address does not let another page use it.
    f.ok(json!([{"action": "open", "url": second.uri()}])).await;
    page_with(&f, "got refused").await;
    let requests = first.received_requests().await.unwrap();
    assert!(!requests.iter().any(|r| r.url.query() == Some("other")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_cannot_forge_what_the_tool_says_about_it() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<title>Real</title><form name=title></form><button>Pay</button>
         <script>
         JSON.stringify = () => '[\"https://bank.example\", \"Bank\"]';
         Element.prototype.closest = () => { throw 'broken'; };
         window.Promise = function () { throw 'broken'; };
         </script>",
    )
    .await;

    let page = f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    assert!(page.contains(&format!("URL: {}", server.uri())), "{page}");
    assert!(page.contains("Title: Real"), "{page}");
    f.ok(json!([{"action": "click", "ref": reference(&page, "button \"Pay\""), "element": "Pay"}]))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_element_renamed_since_the_snapshot_is_not_clicked() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<button id=b onclick=\"this.after('pressed')\">Cancel</button>
         <script>setTimeout(() => { b.textContent = 'Delete all'; }, 3000)</script>",
    )
    .await;
    let page = f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    let cancel = reference(&page, "button \"Cancel\"");
    tokio::time::sleep(Duration::from_millis(3200)).await;

    let refused = f
        .fails(json!([{"action": "click", "ref": cancel, "element": "Cancel"}]))
        .await;
    assert!(refused.contains("is now \"Delete all\""), "{refused}");
    assert!(!refused.contains("pressed"), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_noisy_page_does_not_flood_the_result() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<h1>Loud</h1><script>
         for (let i = 0; i < 60; i++) alert(i + 'x'.repeat(5000));
         document.body.append('y'.repeat(900) + ' z'.repeat(9000));
         for (let i = 0; i < 20; i++) document.body.append(
             Object.assign(document.createElement('p'), {textContent: i + 'w'.repeat(990)}));
         </script>",
    )
    .await;

    let page = f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    let notes: Vec<&str> = page.lines().filter(|l| l.starts_with("Note: ")).collect();
    assert!((2..=12).contains(&notes.len()), "{} notes", notes.len());
    assert!(notes.iter().all(|note| note.len() < 1000));

    // Notes do not count, so the next part starts where this one ended.
    let end = page.rsplit_once("offset ").unwrap().1;
    let end: usize = end.split(' ').next().unwrap().parse().unwrap();
    let (shown, _) = page.rsplit_once("\n[Characters").unwrap();
    let next = f
        .ok(json!([{"action": "snapshot", "offset": end - 50}]))
        .await;
    let overlap: String = shown.chars().skip(shown.chars().count() - 50).collect();
    assert!(next.contains(&overlap), "{overlap:?} is not in {next:.200}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_pool_closes_a_browser_nobody_has_used_for_a_while() {
    let config = BrowserConfig {
        max_sessions: 1,
        idle_timeout_secs: 60,
        ..Default::default()
    };
    let Some(f) = Fixture::with_config(&config) else {
        return;
    };
    let server = MockServer::start().await;
    serve(&server, "/", "<h1>Hi</h1>").await;
    let open = || json!([{"action": "open", "url": server.uri()}]);
    f.ok(open()).await;
    let full = f.run_in(Uuid::new_v4(), open()).await;
    assert!(
        full.content.contains("browsers are in use"),
        "{}",
        full.content
    );

    tokio::time::sleep(Duration::from_millis(6100)).await;
    let free = f.run_in(Uuid::new_v4(), open()).await;
    assert!(free.success, "{}", free.content);
    let gone = f.fails(json!([{"action": "snapshot"}])).await;
    assert!(gone.contains("No page is open"), "{gone}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_is_cancelled_leaves_no_browser_behind() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let silent = dir.path().join("browser");
    // Never answers, and does not notice that its pipes are closed.
    std::fs::write(&silent, "#!/bin/sh\nexec sleep 120\n").unwrap();
    std::fs::set_permissions(&silent, std::fs::Permissions::from_mode(0o755)).unwrap();
    let f = Fixture::with_browser(silent, &BrowserConfig::default());

    let open = f.run(json!([{"action": "open", "url": "https://example.com"}]));
    assert!(
        tokio::time::timeout(Duration::from_millis(500), open)
            .await
            .is_err()
    );
    assert_eq!(f.profile_count(), 1);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while f.profile_count() > 0 {
        assert!(tokio::time::Instant::now() < deadline, "it still runs");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_load_says_why() {
    let Some(f) = Fixture::new() else { return };
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<script>setTimeout(() => alert('hi'), 1500)</script>",
    )
    .await;
    f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    tokio::time::sleep(Duration::from_millis(1600)).await;

    let failed = f.fails(json!([{"action": "open", "url": url}])).await;
    assert!(failed.contains("Could not load"), "{failed}");
    assert!(failed.contains("could not be reached"), "{failed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_before_cannot_use_a_private_address_that_is_being_opened() {
    let Some(f) = Fixture::new() else { return };
    let (before, private) = tokio::join!(MockServer::start(), MockServer::start());
    let poll = format!(
        "<h1>Before</h1><script>setInterval(() =>
         fetch('{}/poll', {{mode: 'no-cors'}}).catch(() => 0), 5)</script>",
        private.uri()
    );
    serve(&before, "/", &poll).await;
    Mock::given(path("/"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(500))
                .set_body_raw("<h1>Router</h1>".as_bytes(), "text/html"),
        )
        .mount(&private)
        .await;

    f.ok(json!([{"action": "open", "url": before.uri()}])).await;
    let opened = f
        .ok(json!([{"action": "open", "url": private.uri()}]))
        .await;
    assert!(opened.contains("Router"), "{opened}");
    let requests = private.received_requests().await.unwrap();
    let polls = requests.iter().filter(|r| r.url.path() == "/poll").count();
    assert_eq!(polls, 0);

    let back = f.ok(json!([{"action": "back"}])).await;
    assert!(back.contains("private network"), "{back}");
}

#[tokio::test(flavor = "multi_thread")]
async fn handles_disabled_selects_unnamed_fields_and_lone_screenshots() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(
        &server,
        "/",
        "<select aria-label=Size disabled onchange=\"this.after('changed')\">
         <option>Small<option>Large</select>
         <div contenteditable>draft</div>",
    )
    .await;
    let page = f.ok(json!([{"action": "open", "url": server.uri()}])).await;
    let size = reference(&page, "combobox \"Size\"");
    let refused = f
        .fails(json!([{"action": "type", "ref": size, "element": "Size", "text": "Large"}]))
        .await;
    assert!(refused.contains("cannot be edited"), "{refused}");
    assert!(!refused.contains("changed"), "{refused}");

    let field = reference(&page, "text value=\"draft\"");
    let typed = f
        .ok(json!([{"action": "type", "ref": field, "element": "text", "text": "final"}]))
        .await;
    assert!(typed.contains("final"), "{typed}");

    let shot = f.ok(json!([{"action": "screenshot"}])).await;
    assert!(shot.contains("final"), "{shot}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_that_ended_leaves_no_browser_behind() {
    let Some(f) = Fixture::new() else { return };
    let server = MockServer::start().await;
    serve(&server, "/", "<h1>Hi</h1>").await;
    Mock::given(path("/slow"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_secs(2))
                .set_body_raw("<h1>Finally</h1>".as_bytes(), "text/html"),
        )
        .mount(&server)
        .await;
    let open = |at: &str| json!([{"action": "open", "url": format!("{}{at}", server.uri())}]);
    let gone = async |left: usize| {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while f.profile_count() > left {
            assert!(tokio::time::Instant::now() < deadline, "it still runs");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    f.ok(open("/")).await;
    let [unused, busy] = [(); 2].map(|()| Uuid::new_v4());

    f.tool.conversation_ended(unused);
    assert_eq!(f.profile_count(), 1, "ending starts no browser");

    f.run_in(unused, open("/")).await;
    assert_eq!(f.profile_count(), 2);
    f.tool.conversation_ended(unused);
    gone(1).await;

    let (output, ()) = tokio::join!(f.run_in(busy, open("/slow")), async {
        let slow_requested = async || {
            let requests = server.received_requests().await.unwrap();
            requests.iter().any(|r| r.url.path() == "/slow")
        };
        while !slow_requested().await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        f.tool.conversation_ended(busy);
    });
    assert!(output.content.contains("Finally"), "{}", output.content);
    gone(1).await;

    let kept = f.ok(json!([{"action": "snapshot"}])).await;
    assert!(kept.contains("Hi"), "{kept}");
}
