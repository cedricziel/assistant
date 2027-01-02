//! Builtin handler for the `bash` tool — runs a bash command as a subprocess.
//!
//! Output is capped per stream (stdout / stderr) while the command runs, so a
//! chatty command never buffers more than twice the cap. When truncation is
//! necessary the **tail** of the output is kept (matching the approach used by
//! OpenClaw) because the most recent output — error messages, final status
//! lines — is almost always the most relevant part.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use anyhow::Result;
use assistant_core::permission::{WorkspaceRoots, resolve_real_path};
use assistant_core::tool_render::{TerminalData, ToolRenderData};
use assistant_core::{
    Attachment, ToolHandler, ToolOutput, runtime_workspace_dir,
    types::conversation::ExecutionContext, types::permissions::LimitsConfig,
};
use async_trait::async_trait;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::time::Duration;
use tracing::debug;

use super::leash::{Leash, lead_own_group};

const DEFAULT_TIMEOUT_SECS: u64 = 120;

/// Render budget per stream for the terminal view (design D4). Much smaller
/// than the LLM-facing `bash_max_output_chars`.
const RENDER_TAIL_BYTES: usize = 12 * 1024;

/// How long the readers get to drain their pipes after a timed-out child is killed.
const READER_GRACE: Duration = Duration::from_secs(1);

/// Keeps the last `cap` bytes of a stream without holding more than `2 * cap`.
struct TailBuffer {
    cap: usize,
    buf: Vec<u8>,
    total: usize,
}

impl TailBuffer {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            buf: Vec::new(),
            total: 0,
        }
    }

    fn push(&mut self, chunk: &[u8]) {
        self.total += chunk.len();
        self.buf.extend_from_slice(chunk);
        if self.buf.len() > self.cap.saturating_mul(2) {
            self.buf.drain(..self.buf.len() - self.cap);
        }
    }

    /// The kept tail as text, the total bytes seen, and whether bytes were dropped.
    fn snapshot(&self) -> (String, usize, bool) {
        let start = self.buf.len().saturating_sub(self.cap);
        let text = String::from_utf8_lossy(&self.buf[start..]).into_owned();
        (text, self.total, self.total > self.cap)
    }
}

/// A [`TailBuffer`] filled by a reader task and read by the handler, so the
/// captured tail survives a reader that never sees EOF.
type SharedTail = Arc<Mutex<TailBuffer>>;

fn lock(tail: &SharedTail) -> MutexGuard<'_, TailBuffer> {
    tail.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

async fn read_tail<R: AsyncRead + Unpin>(mut reader: R, tail: SharedTail) {
    let mut chunk = [0u8; 8192];
    while let Ok(n) = reader.read(&mut chunk).await {
        if n == 0 {
            break;
        }
        lock(&tail).push(&chunk[..n]);
    }
}

/// The last [`RENDER_TAIL_BYTES`] of `text`, cut on a char boundary.
fn render_tail(text: &str) -> (String, bool) {
    if text.len() <= RENDER_TAIL_BYTES {
        return (text.to_string(), false);
    }
    let start = text.ceil_char_boundary(text.len() - RENDER_TAIL_BYTES);
    (text[start..].to_string(), true)
}

/// The `terminal` render payload for a finished or timed-out command.
fn terminal_render(
    command: &str,
    exit_code: Option<i32>,
    stdout: &(String, bool),
    stderr: &(String, bool),
    started: Instant,
    timed_out: bool,
) -> ToolRenderData {
    let (stdout_text, stdout_cut) = render_tail(&stdout.0);
    let (stderr_text, stderr_cut) = render_tail(&stderr.0);
    ToolRenderData::Terminal(TerminalData {
        command: command.to_string(),
        exit_code,
        stdout: stdout_text,
        stderr: stderr_text,
        stdout_truncated: stdout.1 || stdout_cut,
        stderr_truncated: stderr.1 || stderr_cut,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        timed_out,
    })
}

/// Image file extensions we recognise for automatic attachment.
const IMAGE_EXTENSIONS: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("bmp", "image/bmp"),
];

/// Maximum image file size we'll auto-attach (10 MB).
const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

/// Scan stdout for absolute file paths that point to images on disk.
/// Returns a list of [`Attachment`]s for each file that exists, is within the
/// size limit and resolves (symlinks included) to a location inside `roots`.
async fn collect_image_attachments(text: &str, roots: &WorkspaceRoots) -> Vec<Attachment> {
    let mut attachments = Vec::new();
    for token in text.split_whitespace() {
        // Only consider tokens that look like absolute paths.
        let token = token.trim_matches(|c: char| c == '\'' || c == '"' || c == '`');
        if !token.starts_with('/') {
            continue;
        }
        let Ok(resolved) = resolve_real_path(token, None) else {
            continue;
        };
        if !roots.contains(&resolved) {
            continue;
        }
        let path = resolved.as_path();
        let ext = match path.extension().and_then(|e| e.to_str()) {
            Some(e) => e.to_lowercase(),
            None => continue,
        };
        let mime = match IMAGE_EXTENSIONS.iter().find(|(e, _)| *e == ext) {
            Some((_, m)) => *m,
            None => continue,
        };
        // Check file existence and size asynchronously.
        let meta = match tokio::fs::metadata(path).await {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES {
            continue;
        }
        if let Ok(data) = tokio::fs::read(path).await {
            let filename = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            attachments.push(Attachment::new(filename, mime, data));
        }
    }
    attachments
}

#[derive(Default)]
pub struct BashHandler {
    limits: LimitsConfig,
    extra_roots: Vec<String>,
}

impl BashHandler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Timeout and output limits (`[permissions.limits]`).
    pub fn with_limits(mut self, limits: LimitsConfig) -> Self {
        self.limits = limits;
        self
    }

    /// Directories, besides the persona workspace, whose images may be auto-attached.
    pub fn with_extra_roots(mut self, roots: Vec<String>) -> Self {
        self.extra_roots = roots;
        self
    }
}

#[async_trait]
impl ToolHandler for BashHandler {
    fn name(&self) -> &str {
        "bash"
    }

    fn callable_from_code(&self) -> bool {
        true
    }

    fn description(&self) -> &str {
        "Run a bash command and return its stdout/stderr. Use for automation tasks that do not require user confirmation. \
         A call that times out or is cancelled kills everything the command started. \
         For work that should outlive the call, use the `process` tool."
    }

    fn params_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": {"type": "string", "description": "The bash command to execute"},
                "working_dir": {"type": "string", "description": "Optional working directory for the command"},
                "timeout_secs": {"type": "integer", "minimum": 1, "description": "Timeout in seconds (default: 120)"}
            },
            "required": ["command"]
        })
    }

    fn is_mutating(&self) -> bool {
        true
    }

    fn output_schema(&self) -> Option<serde_json::Value> {
        ToolRenderData::schema("terminal")
    }

    async fn run(
        &self,
        params: HashMap<String, serde_json::Value>,
        ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let command = match params.get("command").and_then(|v| v.as_str()) {
            Some(c) => c.to_string(),
            None => {
                return Ok(ToolOutput::error("Missing required parameter 'command'"));
            }
        };

        let working_dir = params
            .get("working_dir")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| runtime_workspace_dir().map(|path| path.to_string_lossy().to_string()));

        let timeout_secs = params
            .get("timeout_secs")
            .and_then(|v| v.as_u64())
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .min(self.limits.bash_max_timeout_secs);

        debug!(
            "bash: running command: {} (timeout: {}s)",
            command, timeout_secs
        );

        let mut cmd = tokio::process::Command::new("bash");
        cmd.kill_on_drop(true);
        cmd.arg("-c").arg(&command);
        // The server's own input is not the command's to read. In its own
        // process group it could not read a terminal anyway.
        cmd.stdin(std::process::Stdio::null());
        lead_own_group(&mut cmd);
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());

        if let Some(ref dir) = working_dir {
            cmd.current_dir(dir);
        }

        let timeout = Duration::from_secs(timeout_secs);
        let cap = self.limits.bash_max_output_chars;

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                return Ok(ToolOutput::error(format!(
                    "Failed to spawn command '{}': {}",
                    command, e
                )));
            }
        };
        let leash = match Leash::hold(&child) {
            Ok(leash) => leash,
            Err(e) => {
                return Ok(ToolOutput::error(format!(
                    "Failed to supervise command '{}': {}",
                    command, e
                )));
            }
        };
        let (Some(stdout_pipe), Some(stderr_pipe)) = (child.stdout.take(), child.stderr.take())
        else {
            return Ok(ToolOutput::error("spawned command has no piped output"));
        };

        let started = Instant::now();
        let stdout_tail: SharedTail = Arc::new(Mutex::new(TailBuffer::new(cap)));
        let stderr_tail: SharedTail = Arc::new(Mutex::new(TailBuffer::new(cap)));
        // One task owns both readers; it is awaited through `&mut` so it can
        // still be awaited (or aborted) after the timeout drops the wait below.
        let mut drain = tokio::spawn({
            let (out, err) = (Arc::clone(&stdout_tail), Arc::clone(&stderr_tail));
            async move {
                tokio::join!(read_tail(stdout_pipe, out), read_tail(stderr_pipe, err));
            }
        });

        let waited = tokio::time::timeout(timeout, async {
            let status = child.wait().await;
            let _ = (&mut drain).await;
            status
        })
        .await;

        let timed_out = waited.is_err();
        if timed_out {
            leash.kill().await;
            let _ = child.kill().await;
            // A process that left the group may hold a pipe open past the
            // kill, so bound the wait and keep what the readers captured.
            let _ = tokio::time::timeout(READER_GRACE, &mut drain).await;
            drain.abort();
        } else {
            leash.release().await;
        }
        let stdout_snapshot = lock(&stdout_tail).snapshot();
        let stderr_snapshot = lock(&stderr_tail).snapshot();

        match waited {
            Err(_elapsed) => {
                let render = terminal_render(
                    &command,
                    None,
                    &(stdout_snapshot.0, stdout_snapshot.2),
                    &(stderr_snapshot.0, stderr_snapshot.2),
                    started,
                    true,
                );
                Ok(ToolOutput::error(format!(
                    "Command timed out after {} seconds: {}",
                    timeout_secs, command
                ))
                .with_render(render))
            }
            Ok(Err(e)) => Ok(ToolOutput::error(format!(
                "Failed to run command '{}': {}",
                command, e
            ))),
            Ok(Ok(status)) => {
                let exit_code = status.code();
                let (stdout, stdout_total, stdout_truncated) = stdout_snapshot;
                let (stderr, stderr_total, stderr_truncated) = stderr_snapshot;
                let mut parts: Vec<String> = Vec::new();
                parts.push(format!("Exit code: {}", exit_code.unwrap_or(-1)));

                if !stdout.is_empty() {
                    if stdout_truncated {
                        parts.push(format!(
                            "[stdout truncated — showing last {} of {} chars]",
                            cap, stdout_total,
                        ));
                    }
                    parts.push(format!("stdout:\n{}", stdout.trim_end()));
                }
                if !stderr.is_empty() {
                    if stderr_truncated {
                        parts.push(format!(
                            "[stderr truncated — showing last {} of {} chars]",
                            cap, stderr_total,
                        ));
                    }
                    parts.push(format!("stderr:\n{}", stderr.trim_end()));
                }
                if stdout.is_empty() && stderr.is_empty() {
                    parts.push("(no output)".to_string());
                }

                let render = terminal_render(
                    &command,
                    exit_code,
                    &(stdout.clone(), stdout_truncated),
                    &(stderr, stderr_truncated),
                    started,
                    false,
                );

                // Auto-attach images referenced by path in stdout so they
                // flow to the user via the interface (Slack upload, etc.)
                // without polluting the conversation context.
                let roots = WorkspaceRoots::for_agent(&ctx.agent_id, &self.extra_roots);
                let images = collect_image_attachments(&stdout, &roots).await;

                // A non-zero exit is a failure for the timeline; the text the
                // LLM sees is the same either way (design D11).
                let content = parts.join("\n\n");
                let mut result = if exit_code == Some(0) {
                    ToolOutput::success(content)
                } else {
                    ToolOutput::error(content)
                }
                .with_render(render);
                if !images.is_empty() {
                    debug!(
                        count = images.len(),
                        "bash: auto-attaching image files from output"
                    );
                    result = result.with_attachments(images);
                }
                Ok(result)
            }
        }
    }
}
