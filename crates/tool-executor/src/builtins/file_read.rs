//! Builtin handler for file-read tool — reads a file inside the workspace roots.

use anyhow::Result;
use assistant_core::tool_render::{CodeFileData, ToolRenderData};
use assistant_core::{ToolHandler, ToolOutput, types::conversation::ExecutionContext};
use async_trait::async_trait;
use std::collections::HashMap;
use std::path::Path;
use tokio::io::AsyncReadExt;
use tracing::debug;

use super::render_lang::language_for_path;

const DEFAULT_LIMIT: u64 = 2_000;

/// Most bytes of file content in one result.
const MAX_CONTENT_BYTES: usize = 40_000;

/// Render budget for the `code_file` view (design D4): `content` has at most
/// this many bytes, independent of the LLM-facing budget.
const MAX_RENDER_CONTENT_BYTES: usize = 24 * 1024;

const CHUNK_BYTES: usize = 64 * 1024;
/// A file with a NUL byte this early is taken for binary.
const BINARY_PROBE_BYTES: usize = 8_000;

#[derive(Default)]
pub struct FileReadHandler {
    extra_roots: Vec<String>,
}

impl FileReadHandler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Allow access to these directories in addition to the persona workspace.
    pub fn with_extra_roots(mut self, roots: Vec<String>) -> Self {
        self.extra_roots = roots;
        self
    }
}

#[async_trait]
impl ToolHandler for FileReadHandler {
    fn name(&self) -> &str {
        "file-read"
    }

    fn callable_from_code(&self) -> bool {
        true
    }

    fn description(&self) -> &str {
        "Read a text file inside the workspace. Returns numbered lines as `LINE|TEXT`; the number \
         and `|` are not part of the file. A long file returns its first part and the offset to \
         continue from."
    }

    fn params_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Absolute or ~-relative path to the file"},
                "offset": {"type": "integer", "description": "First line to return, counted from 1 (default: 1). Negative reads the last N lines"},
                "limit": {"type": "integer", "minimum": 1, "description": "Max lines to return (default: 2000)"}
            },
            "required": ["path"]
        })
    }

    fn output_schema(&self) -> Option<serde_json::Value> {
        ToolRenderData::schema("code_file")
    }

    async fn run(
        &self,
        params: HashMap<String, serde_json::Value>,
        ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let path_str = match params.get("path").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => return Ok(ToolOutput::error("Missing required parameter 'path'")),
        };

        let offset = int_param(&params, "offset").unwrap_or(1);
        let limit = int_param(&params, "limit")
            .and_then(|n| u64::try_from(n).ok())
            .unwrap_or(DEFAULT_LIMIT)
            .max(1);

        let path = match super::confine::confine(ctx, &self.extra_roots, &path_str) {
            Ok(p) => p,
            Err(refusal) => return Ok(ToolOutput::error(refusal)),
        };
        debug!(path = %path.display(), "file-read access");

        let page = match read_page(&path, offset, limit).await {
            Ok(page) => page,
            Err(e) => {
                return Ok(ToolOutput::error(format!(
                    "Failed to read '{}': {}",
                    path.display(),
                    e
                )));
            }
        };

        let output = format!("File: {}\n\n{}", path.display(), page.numbered());
        let render_content = cut_to_bytes(&page.text, MAX_RENDER_CONTENT_BYTES);
        let render = ToolRenderData::CodeFile(CodeFileData {
            path: path.display().to_string(),
            language: language_for_path(&path).map(str::to_string),
            content: render_content.to_string(),
            truncated: !page.is_whole_file() || render_content.len() < page.text.len(),
            total_chars: page.total_chars,
        });
        Ok(ToolOutput::success(output).with_render(render))
    }
}

/// An integer parameter; some models send `2.0` for `2`.
fn int_param(params: &HashMap<String, serde_json::Value>, name: &str) -> Option<i64> {
    let value = params.get(name)?;
    value.as_i64().or_else(|| value.as_f64().map(|f| f as i64))
}

/// Consecutive lines of a file.
struct Page {
    /// The lines, without the last line's newline.
    text: String,
    first_line: u64,
    /// Last line in `text`, or `first_line - 1` when there is none.
    last_line: u64,
    /// Whether the last line is missing its end.
    line_cut: bool,
    total_lines: u64,
    total_chars: u64,
}

impl Page {
    fn is_whole_file(&self) -> bool {
        self.first_line == 1 && self.last_line == self.total_lines && !self.line_cut
    }

    fn numbered(&self) -> String {
        if self.total_lines == 0 {
            return "[Empty file]".to_string();
        }
        if self.last_line < self.first_line {
            return format!(
                "[No line {}: the file has {} lines]",
                self.first_line, self.total_lines
            );
        }
        let mut out = (self.first_line..)
            .zip(self.text.split('\n'))
            .map(|(number, line)| format!("{number}|{line}"))
            .collect::<Vec<_>>()
            .join("\n");
        if self.is_whole_file() {
            return out;
        }
        out.push_str(&format!(
            "\n\n[Lines {}-{} of {}",
            self.first_line, self.last_line, self.total_lines
        ));
        if self.line_cut {
            out.push_str(&format!(
                ". Line {} was cut at {MAX_CONTENT_BYTES} bytes and its rest cannot be read with \
                 this tool",
                self.last_line
            ));
        }
        if self.last_line < self.total_lines {
            out.push_str(&format!(". Continue with offset={}", self.last_line + 1));
        }
        out.push(']');
        out
    }
}

/// Read up to `limit` lines from `offset`, stopping before the line that
/// would pass [`MAX_CONTENT_BYTES`]. Memory use does not depend on file size.
async fn read_page(path: &Path, offset: i64, limit: u64) -> std::io::Result<Page> {
    let (total_lines, total_chars) = count(path).await?;
    let first_line = match u64::try_from(offset) {
        Ok(n) => n.max(1),
        Err(_) => total_lines.saturating_sub(offset.unsigned_abs()) + 1,
    };
    let end_line = first_line.saturating_add(limit).min(total_lines + 1);

    let mut file = tokio::fs::File::open(path).await?;
    let mut chunk = vec![0u8; CHUNK_BYTES];
    let mut kept: Vec<u8> = Vec::new();
    let mut line = 1;
    // One byte past the budget tells a full page from an overfull one.
    while line < end_line && kept.len() <= MAX_CONTENT_BYTES {
        let n = file.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        for part in chunk[..n].split_inclusive(|b| *b == b'\n') {
            if line >= first_line && line < end_line {
                let room = (MAX_CONTENT_BYTES + 1).saturating_sub(kept.len());
                kept.extend_from_slice(&part[..part.len().min(room)]);
            }
            line += u64::from(part.ends_with(b"\n"));
        }
    }

    let mut line_cut = false;
    // A newline right after the budget ends the last line, so nothing is lost.
    if kept.len() > MAX_CONTENT_BYTES && !kept.ends_with(b"\n") {
        kept.truncate(MAX_CONTENT_BYTES);
        match kept.iter().rposition(|b| *b == b'\n') {
            Some(end) => kept.truncate(end + 1),
            None => {
                line_cut = true;
                // Drop a character split by the cut.
                if let Err(e) = std::str::from_utf8(&kept)
                    && e.error_len().is_none()
                {
                    kept.truncate(e.valid_up_to());
                }
            }
        }
    }
    let lines = line_count(&kept);
    if kept.ends_with(b"\n") {
        kept.pop();
    }
    Ok(Page {
        text: String::from_utf8_lossy(&kept).into_owned(),
        first_line,
        last_line: first_line + lines - 1,
        line_cut,
        total_lines,
        total_chars,
    })
}

/// Lines and characters (UTF-8 lead bytes) in the file at `path`.
async fn count(path: &Path) -> std::io::Result<(u64, u64)> {
    let mut file = tokio::fs::File::open(path).await?;
    let mut chunk = vec![0u8; CHUNK_BYTES];
    let (mut newlines, mut chars, mut last) = (0u64, 0u64, b'\n');
    loop {
        let n = file.read(&mut chunk).await?;
        let Some(end) = chunk[..n].last() else {
            return Ok((newlines + u64::from(last != b'\n'), chars));
        };
        if chunk[..n].iter().take(BINARY_PROBE_BYTES).any(|b| *b == 0) && chars == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "it is a binary file",
            ));
        }
        last = *end;
        for byte in &chunk[..n] {
            newlines += u64::from(*byte == b'\n');
            chars += u64::from((byte & 0xC0) != 0x80);
        }
    }
}

fn line_count(bytes: &[u8]) -> u64 {
    bytes.split_inclusive(|b| *b == b'\n').count() as u64
}

/// The longest prefix of `text` with at most `max_bytes` bytes, cut on a
/// char boundary.
fn cut_to_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
