//! One browser process with one tab.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr, Command};
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};
use tracing::{debug, info};

use crate::cdp::{Cdp, Event, lock};
use crate::guard::Guard;
use crate::snapshot::outline;

const START_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest wait for a page to load before reading it as it is.
const LOAD_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a click or key may take to start a navigation.
const REACTION_TIME: Duration = Duration::from_millis(150);
/// Longest wait for the error output of a browser that did not start.
const EXIT_TIMEOUT: Duration = Duration::from_secs(3);
/// Lines of error output to report.
const ERROR_LINES: usize = 3;

/// Gives the browser our pipes as descriptors 3 and 4, where it expects
/// DevTools commands and answers, and deletes its profile once it is gone. The
/// browser exits when the pipes close, so all this also happens when this
/// process is killed.
const LAUNCH_SCRIPT: &str = r#"
exec 3<&0 4>&1 </dev/null >/dev/null
"$0" "$@" &
browser=$!
trap 'kill $browser' TERM
wait $browser
wait $browser
exec 3<&- 4>&- 2>/dev/null
rm -rf "$BROWSER_PROFILE" || { sleep 1; rm -rf "$BROWSER_PROFILE"; }
"#;

const FLAGS: [&str; 15] = [
    "--headless=new",
    "--remote-debugging-pipe",
    "--block-new-web-contents",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-dev-shm-usage",
    "--disable-extensions",
    "--disable-sync",
    "--mute-audio",
    "--no-default-browser-check",
    "--no-first-run",
    "--password-store=basic",
    "--use-mock-keychain",
    "--window-size=1280,900",
];

/// Resolves once the page has not changed for 300 ms, or after 2 s.
const WAIT_UNTIL_QUIET: &str = "new Promise(resolve => {
    let timer;
    const done = () => { observer.disconnect(); resolve(); };
    const restart = () => { clearTimeout(timer); timer = setTimeout(done, 300); };
    const observer = new MutationObserver(restart);
    observer.observe(document, {subtree: true, childList: true, characterData: true});
    restart();
    setTimeout(done, 2000);
})";

/// Whether a click at (x, y) reaches `this`. Also keeps a link that would open
/// a new tab in this one.
const PREPARE_CLICK: &str = "function(x, y) {
    const link = this.closest('a[target], area[target]');
    if (link) link.removeAttribute('target');
    if (this.form) this.form.removeAttribute('target');
    const hit = this.getRootNode().elementFromPoint(x, y);
    if (!hit || this.contains(hit) || hit.contains(this)) return '';
    if (hit.closest('label') && hit.closest('label').control === this) return '';
    return hit.tagName.toLowerCase() + (hit.id ? '#' + hit.id : '');
}";

/// Focuses `this` with its content selected, so typing replaces it. For a
/// `<select>`, chooses the option instead.
const PREPARE_TYPING: &str = "function(text) {
    if (this.tagName === 'SELECT') {
        const options = [...this.options];
        const option = options.find(o => o.label.trim() === text || o.value === text);
        if (!option) {
            return {error: 'No such option. Options: ' + options.map(o => o.label.trim()).join(', ')};
        }
        option.selected = true;
        this.dispatchEvent(new Event('input', {bubbles: true}));
        this.dispatchEvent(new Event('change', {bubbles: true}));
        return {done: true};
    }
    if (this.disabled || this.readOnly) return {error: 'The field cannot be edited'};
    this.focus();
    if (this.isContentEditable) {
        getSelection().selectAllChildren(this);
    } else if (typeof this.select === 'function') {
        this.select();
    } else {
        return {error: 'Not a text field or a select'};
    }
    return {};
}";

/// What the event task learns about the page.
struct State {
    guard: Guard,
    /// Refs of the latest snapshot and what they name. Empty once the page is
    /// replaced.
    refs: Mutex<HashMap<i64, String>>,
    notices: Mutex<Vec<String>>,
    loading: watch::Sender<bool>,
}

/// A running browser showing one page.
pub struct Session {
    page: Cdp,
    state: Arc<State>,
    child: Child,
}

impl Session {
    /// Start `executable` with an empty profile under `profiles`.
    pub async fn launch(executable: &Path, profiles: &Path) -> Result<Self> {
        let profile = tempfile::Builder::new()
            .prefix("assistant-browser-")
            .tempdir_in(profiles)
            .context("Could not create a browser profile")?;
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", LAUNCH_SCRIPT])
            .arg(executable)
            .args(FLAGS)
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .arg("about:blank")
            // The server's environment holds API keys.
            .env_clear()
            .env("HOME", profile.path())
            .env("BROWSER_PROFILE", profile.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Ctrl-C in the terminal is for this process.
            .process_group(0);
        for name in ["PATH", "LANG", "TZ", "TMPDIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let mut child = command.spawn().context("Could not start the browser")?;
        // From here on the script deletes it.
        let _ = profile.keep();
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            bail!("The browser has no pipes");
        };
        let errors = tokio::spawn(read_errors(stderr));
        let (browser, events) = Cdp::connect(stdout, stdin);
        let state = Arc::new(State {
            guard: Guard::default(),
            refs: Mutex::default(),
            notices: Mutex::default(),
            loading: watch::channel(false).0,
        });
        let page = match timeout(START_TIMEOUT, attach(&browser, events, &state)).await {
            Ok(Ok(page)) => page,
            failed => {
                let why = match failed {
                    Ok(Err(e)) => e.to_string(),
                    _ => "it did not answer in time".to_string(),
                };
                browser.close();
                let errors = timeout(EXIT_TIMEOUT, errors).await;
                let errors = errors.ok().and_then(Result::ok).unwrap_or_default();
                bail!("The browser did not start: {why}. {}", errors.join(" "));
            }
        };
        info!(executable = %executable.display(), "started a browser");
        Ok(Self { page, state, child })
    }

    /// Whether the browser process still runs.
    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Load `url`.
    pub async fn open(&self, url: &str) -> Result<()> {
        let url = self.state.guard.open(url).map_err(|e| anyhow!(e))?;
        let result = self
            .page
            .call("Page.navigate", json!({"url": url.as_str()}))
            .await?;
        if let Some(error) = result["errorText"].as_str() {
            self.state.loading.send_replace(false);
            match self.take_notices().as_slice() {
                [] => bail!("Could not load {url}: {error}"),
                notices => bail!("{}", notices.join("\n")),
            }
        }
        self.settle().await;
        Ok(())
    }

    /// Go to the previous page of this tab.
    pub async fn back(&self) -> Result<()> {
        let history = self
            .page
            .call("Page.getNavigationHistory", json!({}))
            .await?;
        let entries = history["entries"].as_array().map_or(&[][..], Vec::as_slice);
        let current = history["currentIndex"].as_u64().unwrap_or(0) as usize;
        // The first entry is the blank page the browser starts with.
        let Some(previous) = entries.get(..current).and_then(<[Value]>::last) else {
            bail!("There is no earlier page");
        };
        if previous["url"] == "about:blank" {
            bail!("There is no earlier page");
        }
        self.page
            .call(
                "Page.navigateToHistoryEntry",
                json!({"entryId": previous["id"]}),
            )
            .await?;
        self.settle().await;
        Ok(())
    }

    /// Click the element with `reference`, which must be named `element`.
    pub async fn click(&self, reference: i64, element: &str) -> Result<()> {
        let object = self.resolve(reference, element).await?;
        let node = json!({"backendNodeId": reference});
        let hidden = "The element is not visible";
        self.page
            .call("DOM.scrollIntoViewIfNeeded", node.clone())
            .await
            .context(hidden)?;
        let quads = self
            .page
            .call("DOM.getContentQuads", node)
            .await
            .context(hidden)?;
        let (x, y) = quads["quads"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(center)
            .context(hidden)?;
        let covered_by = self
            .call_on(&object, PREPARE_CLICK, json!([{"value": x}, {"value": y}]))
            .await?;
        if let Some(cover) = covered_by.as_str().filter(|cover| !cover.is_empty()) {
            bail!("The element is covered by <{cover}>. Deal with that first.");
        }
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            let moved = kind == "mouseMoved";
            self.page
                .call(
                    "Input.dispatchMouseEvent",
                    json!({
                        "type": kind, "x": x, "y": y,
                        "button": if moved { "none" } else { "left" },
                        "clickCount": if moved { 0 } else { 1 },
                    }),
                )
                .await?;
        }
        self.settle().await;
        Ok(())
    }

    /// Replace the content of a text field, or choose an option of a select.
    pub async fn fill(&self, reference: i64, element: &str, text: &str) -> Result<()> {
        let object = self.resolve(reference, element).await?;
        let prepared = self
            .call_on(&object, PREPARE_TYPING, json!([{"value": text}]))
            .await?;
        if let Some(error) = prepared["error"].as_str() {
            bail!("{error}");
        }
        if prepared["done"] != true {
            if text.is_empty() {
                self.key("Delete").await?;
            } else {
                self.page
                    .call("Input.insertText", json!({"text": text}))
                    .await?;
            }
        }
        self.settle().await;
        Ok(())
    }

    /// Press a key where the focus is.
    pub async fn press(&self, key: &str) -> Result<()> {
        self.key(key).await?;
        self.settle().await;
        Ok(())
    }

    async fn key(&self, key: &str) -> Result<()> {
        let Some((code, key_code, text)) = key_details(key) else {
            bail!("Unknown key '{key}'. Use a key such as Enter, Tab, Escape or ArrowDown.");
        };
        let name = if key == "Space" { " " } else { key };
        for kind in ["keyDown", "keyUp"] {
            let mut event = json!({
                "type": kind, "key": name, "code": code, "windowsVirtualKeyCode": key_code,
            });
            if let (Some(text), "keyDown") = (text, kind) {
                event["text"] = json!(text);
            }
            self.page.call("Input.dispatchKeyEvent", event).await?;
        }
        Ok(())
    }

    /// Scroll by `pages` screens, up if negative.
    pub async fn scroll(&self, pages: i32) -> Result<()> {
        let script =
            format!("window.scrollBy({{top: {pages} * innerHeight, behavior: 'instant'}})");
        self.page
            .call("Runtime.evaluate", json!({"expression": script}))
            .await?;
        self.settle().await;
        Ok(())
    }

    /// The visible part of the page as a PNG.
    pub async fn screenshot(&self) -> Result<Vec<u8>> {
        let shot = self
            .page
            .call("Page.captureScreenshot", json!({"format": "png"}))
            .await?;
        base64::engine::general_purpose::STANDARD
            .decode(shot["data"].as_str().unwrap_or_default())
            .context("The browser returned an unreadable screenshot")
    }

    /// The page as text: URL, title, what happened since the last snapshot,
    /// and an outline whose refs the other actions take.
    pub async fn snapshot(&self) -> Result<String> {
        let place = self
            .evaluate("JSON.stringify([location.href, document.title])")
            .await?;
        let (url, title): (String, String) =
            serde_json::from_str(place.as_str().unwrap_or_default())
                .context("The page could not be read")?;
        let tree = self
            .page
            .call("Accessibility.getFullAXTree", json!({}))
            .await?;
        let outline = outline(tree["nodes"].as_array().map_or(&[][..], Vec::as_slice));
        *lock(&self.state.refs) = outline.refs;

        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut text = format!("URL: {url}\nTitle: {title}\n");
        for notice in self.take_notices() {
            text.push_str(&format!("Note: {notice}\n"));
        }
        text.push('\n');
        text.push_str(match outline.text.as_str() {
            "" => "(the page is empty)\n",
            outline => outline,
        });
        Ok(text)
    }

    fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.state.notices))
    }

    /// Wait until the page has loaded and stopped changing.
    async fn settle(&self) {
        sleep(REACTION_TIME).await;
        let mut loading = self.state.loading.subscribe();
        let settled = async {
            loop {
                if loading.wait_for(|loading| !loading).await.is_err() {
                    return;
                }
                // Fails when a navigation replaces the page meanwhile.
                let quiet = self.evaluate(WAIT_UNTIL_QUIET).await.is_ok();
                if quiet && !*loading.borrow() {
                    return;
                }
                sleep(Duration::from_millis(50)).await;
            }
        };
        if timeout(LOAD_TIMEOUT, settled).await.is_err() {
            lock(&self.state.notices).push("The page is still loading.".to_string());
        }
    }

    async fn evaluate(&self, script: &str) -> Result<Value> {
        let mut answer = self
            .page
            .call(
                "Runtime.evaluate",
                json!({"expression": script, "awaitPromise": true, "returnByValue": true}),
            )
            .await?;
        if let Some(error) = answer["exceptionDetails"]["text"].as_str() {
            bail!("{error}");
        }
        Ok(answer["result"]["value"].take())
    }

    /// The remote object of the element with `reference`. Checks its name, so
    /// that what a user approved is what the action hits.
    async fn resolve(&self, reference: i64, element: &str) -> Result<String> {
        let gone = || anyhow!("No element has ref {reference} now. Take a new snapshot.");
        let Some(label) = lock(&self.state.refs).get(&reference).cloned() else {
            return Err(gone());
        };
        if !names(element, &label) {
            bail!("ref {reference} is {label:?}, not {element:?}");
        }
        let node = self
            .page
            .call("DOM.resolveNode", json!({"backendNodeId": reference}))
            .await
            .map_err(|_| gone())?;
        Ok(node["object"]["objectId"]
            .as_str()
            .ok_or_else(gone)?
            .to_string())
    }

    async fn call_on(&self, object_id: &str, function: &str, arguments: Value) -> Result<Value> {
        let mut answer = self
            .page
            .call(
                "Runtime.callFunctionOn",
                json!({
                    "objectId": object_id, "functionDeclaration": function,
                    "arguments": arguments, "returnByValue": true,
                }),
            )
            .await?;
        if let Some(error) = answer["exceptionDetails"]["text"].as_str() {
            bail!("The page refused the action: {error}");
        }
        Ok(answer["result"]["value"].take())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.page.close();
    }
}

/// The first lines of error output. Reads all of it, so the browser never
/// waits for space in the pipe.
async fn read_errors(stderr: ChildStderr) -> Vec<String> {
    let mut lines = BufReader::new(stderr).lines();
    let mut first = Vec::new();
    while let Ok(Some(line)) = lines.next_line().await {
        if first.len() < ERROR_LINES && !line.trim().is_empty() {
            first.push(line);
        }
    }
    first
}

/// Attach to the blank tab and start handling its events.
async fn attach(
    browser: &Cdp,
    events: mpsc::UnboundedReceiver<Event>,
    state: &Arc<State>,
) -> Result<Cdp> {
    let targets = browser.call("Target.getTargets", json!({})).await?;
    let target = targets["targetInfos"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|target| target["type"] == "page")
        .and_then(|target| target["targetId"].as_str())
        .context("the browser has no tab")?;
    let attached = browser
        .call(
            "Target.attachToTarget",
            json!({"targetId": target, "flatten": true}),
        )
        .await?;
    let page = browser.for_session(
        attached["sessionId"]
            .as_str()
            .context("the browser returned no session")?,
    );
    // A tab's id is also the id of its main frame.
    tokio::spawn(handle_events(
        events,
        page.clone(),
        state.clone(),
        target.to_string(),
    ));
    page.call("Page.enable", json!({})).await?;
    page.call("DOM.enable", json!({})).await?;
    page.call("Accessibility.enable", json!({})).await?;
    page.call(
        "Fetch.enable",
        json!({"patterns": [{"resourceType": "Document"}]}),
    )
    .await?;
    browser
        .call("Browser.setDownloadBehavior", json!({"behavior": "deny"}))
        .await?;
    Ok(page)
}

async fn handle_events(
    mut events: mpsc::UnboundedReceiver<Event>,
    page: Cdp,
    state: Arc<State>,
    main_frame: String,
) {
    while let Some(Event { method, params }) = events.recv().await {
        let in_main_frame = params["frameId"] == main_frame.as_str();
        match method.as_str() {
            "Fetch.requestPaused" => {
                if in_main_frame {
                    state.loading.send_replace(true);
                }
                let (page, state) = (page.clone(), state.clone());
                tokio::spawn(async move {
                    answer_request(&page, &state, &params, in_main_frame).await;
                });
            }
            "Page.frameStartedLoading" if in_main_frame => {
                state.loading.send_replace(true);
            }
            "Page.frameStoppedLoading" if in_main_frame => {
                state.loading.send_replace(false);
            }
            "Page.frameNavigated" if params["frame"]["parentId"].is_null() => {
                lock(&state.refs).clear();
            }
            "Page.javascriptDialogOpening" => {
                let kind = params["type"].as_str().unwrap_or("alert").to_string();
                // Refusing to leave a page would leave the tab stuck on it.
                let accept = matches!(kind.as_str(), "alert" | "beforeunload");
                if kind != "beforeunload" {
                    lock(&state.notices).push(format!(
                        "The page showed a {kind} dialog, which was {}: {}",
                        if accept { "closed" } else { "declined" },
                        params["message"]
                    ));
                }
                let page = page.clone();
                tokio::spawn(async move {
                    let answer = json!({"accept": accept});
                    let _ = page.call("Page.handleJavaScriptDialog", answer).await;
                });
            }
            _ => {}
        }
    }
    state.loading.send_replace(false);
}

/// Let a page load go ahead, or refuse it.
async fn answer_request(page: &Cdp, state: &State, params: &Value, in_main_frame: bool) {
    let url = params["request"]["url"].as_str().unwrap_or_default();
    let request = &params["requestId"];
    let answered = match state.guard.check(url).await {
        Ok(()) => {
            page.call("Fetch.continueRequest", json!({"requestId": request}))
                .await
        }
        Err(why) => {
            if in_main_frame {
                lock(&state.notices).push(why);
                state.loading.send_replace(false);
            }
            page.call(
                "Fetch.failRequest",
                json!({"requestId": request, "errorReason": "BlockedByClient"}),
            )
            .await
        }
    };
    if let Err(e) = answered {
        debug!(error = %e, "the browser dropped a paused request");
    }
}

/// Whether `element` names the element labelled `label`. A long label may be
/// cut short.
fn names(element: &str, label: &str) -> bool {
    const LONG_ENOUGH: usize = 60;
    let element = element.trim();
    element == label || (element.len() >= LONG_ENOUGH && label.starts_with(element))
}

/// The middle of a quad `[x1, y1, .., x4, y4]`, unless it has no area.
fn center(quad: &Value) -> Option<(f64, f64)> {
    let points: Vec<f64> = quad.as_array()?.iter().filter_map(Value::as_f64).collect();
    let [x1, y1, x2, y2, x3, y3, x4, y4] = points[..] else {
        return None;
    };
    let area = ((x3 - x1) * (y4 - y2) - (x4 - x2) * (y3 - y1)).abs() / 2.0;
    (area >= 1.0).then_some(((x1 + x2 + x3 + x4) / 4.0, (y1 + y2 + y3 + y4) / 4.0))
}

/// `(code, key code, text it types)` of a named key.
fn key_details(key: &str) -> Option<(&'static str, u32, Option<&'static str>)> {
    Some(match key {
        "Enter" => ("Enter", 13, Some("\r")),
        "Tab" => ("Tab", 9, None),
        "Escape" => ("Escape", 27, None),
        "Backspace" => ("Backspace", 8, None),
        "Delete" => ("Delete", 46, None),
        "Space" => ("Space", 32, Some(" ")),
        "ArrowLeft" => ("ArrowLeft", 37, None),
        "ArrowUp" => ("ArrowUp", 38, None),
        "ArrowRight" => ("ArrowRight", 39, None),
        "ArrowDown" => ("ArrowDown", 40, None),
        "PageUp" => ("PageUp", 33, None),
        "PageDown" => ("PageDown", 34, None),
        "Home" => ("Home", 36, None),
        "End" => ("End", 35, None),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_must_match_unless_it_is_long() {
        assert!(names("Delete", "Delete"));
        assert!(!names("Cancel", "Delete"));
        assert!(!names("", "Delete"));
        assert!(!names("Delete", "Delete everything"));
        let long = "a".repeat(200);
        assert!(names(&long[..60], &long));
        assert!(!names(&long[..59], &long));
    }

    #[test]
    fn only_a_visible_quad_has_a_center() {
        assert_eq!(
            center(&json!([0, 0, 10, 0, 10, 20, 0, 20])),
            Some((5.0, 10.0))
        );
        assert_eq!(center(&json!([5, 5, 5, 5, 5, 5, 5, 5])), None);
        assert_eq!(center(&json!([1, 2])), None);
    }
}
