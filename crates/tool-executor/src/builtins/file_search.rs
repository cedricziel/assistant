//! Builtin handler for the `file-search` tool: find files by name, or search
//! their contents.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::Result;
use assistant_core::permission::{
    StaticRules, WorkspaceRoots, glob_literal_dir, resolve_real_path,
};
use assistant_core::{
    ToolHandler, ToolOutput, expand_tilde, types::conversation::ExecutionContext,
};
use async_trait::async_trait;
use glob::{MatchOptions, Pattern};
use regex::Regex;
use serde_json::{Value, json};
use walkdir::WalkDir;

const DEFAULT_LIMIT: usize = 200;
/// Most directory entries one search looks at.
const MAX_ENTRIES: usize = 200_000;
/// Most file content one search reads.
const MAX_TOTAL_BYTES: u64 = 500 * 1024 * 1024;
/// Larger files are skipped by a content search.
const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_LINE_CHARS: usize = 500;
/// Characters kept before the match in a line that is cut.
const LINE_LEAD_CHARS: usize = 100;
const MAX_CONTEXT: usize = 10;
/// A content search stops once its output passes this many bytes.
const MAX_OUTPUT_BYTES: usize = 40_000;
/// A file with a NUL byte this early is taken for binary.
const BINARY_PROBE_BYTES: usize = 8_000;

#[derive(Default)]
pub struct FileSearchHandler {
    extra_roots: Vec<String>,
    rules: StaticRules,
}

impl FileSearchHandler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Allow access to these directories in addition to the persona workspace.
    pub fn with_extra_roots(mut self, roots: Vec<String>) -> Self {
        self.extra_roots = roots;
        self
    }

    /// Leave out the contents of files these rules keep from `file-read`. The
    /// permission check sees only the glob, not the files it matches.
    pub fn with_rules(mut self, rules: StaticRules) -> Self {
        self.rules = rules;
        self
    }
}

#[async_trait]
impl ToolHandler for FileSearchHandler {
    fn name(&self) -> &str {
        "file-search"
    }

    fn callable_from_code(&self) -> bool {
        true
    }

    fn description(&self) -> &str {
        "Find files by name, or search inside them. With only `glob`, lists matching paths. With \
         `regex` too, returns the matching lines of those files with line numbers. Prefer this \
         over find and grep in bash."
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "glob": {"type": "string", "description": "Files to look at, e.g. ~/notes/**/*.md"},
                "regex": {"type": "string", "description": "Search file contents for this regular expression, line by line. (?i) ignores case"},
                "context": {"type": "integer", "minimum": 0, "maximum": MAX_CONTEXT, "description": "Lines to show around each match (default: 0)"},
                "offset": {"type": "integer", "minimum": 0, "description": "Results to skip, to continue a cut-off search (default: 0)"},
                "limit": {"type": "integer", "minimum": 1, "description": "Max paths or matching lines to return (default: 200)"}
            },
            "required": ["glob"]
        })
    }

    fn output_schema(&self) -> Option<Value> {
        Some(json!({
            "type": "object",
            "properties": {
                "paths": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "Paths that matched"
                },
                "truncated": {
                    "type": "boolean",
                    "description": "True if results were cut off"
                }
            },
            "required": ["paths", "truncated"]
        }))
    }

    async fn run(
        &self,
        params: HashMap<String, Value>,
        ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let Some(glob) = params.get("glob").and_then(Value::as_str) else {
            return Ok(ToolOutput::error("Missing required parameter 'glob'"));
        };
        let number = |key: &str| {
            let value = params.get(key)?;
            value
                .as_u64()
                .or_else(|| value.as_f64().map(|f| f as u64))
                .map(|n| n as usize)
        };
        let window = Window {
            offset: number("offset").unwrap_or(0),
            limit: number("limit").unwrap_or(DEFAULT_LIMIT).max(1),
        };

        // The literal prefix (before any glob metacharacter) must lie inside the
        // workspace roots; matches are re-checked below.
        let roots = super::confine::roots(ctx, &self.extra_roots);
        if let Err(outside) = roots.confine(&glob_literal_dir(glob)) {
            return Ok(ToolOutput::error(format!(
                "{outside}; file tools are confined to the workspace roots"
            )));
        }
        let pattern = expand_tilde(glob).to_string_lossy().into_owned();
        let walk = match Walk::new(&pattern) {
            Ok(walk) => walk,
            Err(e) => {
                return Ok(ToolOutput::error(format!(
                    "Invalid glob pattern '{pattern}': {e}"
                )));
            }
        };

        let nothing = |reason: String| match window.offset {
            0 => reason,
            offset => format!("No results at offset {offset}"),
        };
        let Some(regex) = params.get("regex").and_then(Value::as_str) else {
            let found =
                tokio::task::spawn_blocking(move || list_paths(walk, &roots, window)).await?;
            return Ok(found.into_output(&nothing(format!("No files matched '{pattern}'"))));
        };
        let regex = match Regex::new(regex) {
            Ok(regex) => regex,
            Err(e) => return Ok(ToolOutput::error(format!("Invalid regex: {e}"))),
        };
        let search = ContentSearch {
            regex,
            context: number("context").unwrap_or(0).min(MAX_CONTEXT),
            window,
            roots,
            rules: self.rules.clone(),
            agent_id: ctx.agent_id.clone(),
        };
        let found = tokio::task::spawn_blocking(move || search.run(walk)).await?;
        Ok(found.into_output(&nothing(format!("No match in files matching '{pattern}'"))))
    }
}

#[derive(Clone, Copy)]
struct Window {
    offset: usize,
    limit: usize,
}

impl Window {
    fn end(self) -> usize {
        self.offset.saturating_add(self.limit)
    }
}

/// The paths that match a glob, in order. Symlinked directories are not
/// entered, so the walk ends and stays inside the directory it started in.
struct Walk {
    entries: walkdir::IntoIter,
    pattern: Pattern,
    looked_at: usize,
    unreadable: usize,
    stopped: bool,
}

impl Walk {
    fn new(glob: &str) -> Result<Self, glob::PatternError> {
        let pattern = Pattern::new(glob)?;
        let start = glob_literal_dir(glob);
        let rest = glob.strip_prefix(&start).unwrap_or(glob);
        let walk = WalkDir::new(&start).sort_by_file_name();
        let walk = if rest.is_empty() {
            walk.max_depth(0)
        } else if rest.contains("**") {
            walk.min_depth(1)
        } else {
            walk.min_depth(1).max_depth(rest.split('/').count())
        };
        Ok(Self {
            entries: walk.into_iter(),
            pattern,
            looked_at: 0,
            unreadable: 0,
            stopped: false,
        })
    }

    fn matches(&self, path: &Path) -> bool {
        let options = MatchOptions {
            require_literal_separator: true,
            ..MatchOptions::new()
        };
        self.pattern.matches_path_with(path, options)
    }

    /// Record in `found` what the walk left out.
    fn report(&self, found: &mut Found) {
        if self.stopped {
            found.stopped = true;
            found.notes.push(format!(
                "Stopped after {MAX_ENTRIES} files and directories; narrow the glob"
            ));
        }
        if self.unreadable > 0 {
            found
                .notes
                .push(format!("{} path(s) could not be read", self.unreadable));
        }
    }
}

impl Iterator for Walk {
    type Item = PathBuf;

    fn next(&mut self) -> Option<PathBuf> {
        loop {
            if self.looked_at == MAX_ENTRIES {
                self.stopped = true;
                return None;
            }
            self.looked_at += 1;
            match self.entries.next()? {
                Ok(entry) => {
                    let path = entry.into_path();
                    // A walk from `.` yields `./name` for the glob `name`.
                    let path = path
                        .strip_prefix(".")
                        .map(Path::to_path_buf)
                        .unwrap_or(path);
                    if self.matches(&path) {
                        return Some(path);
                    }
                }
                // A start that does not exist is a glob without matches.
                Err(e) if e.depth() == 0 => {}
                Err(_) => self.unreadable += 1,
            }
        }
    }
}

#[derive(Default)]
struct Found {
    text: String,
    paths: Vec<String>,
    /// Where to continue, when results were cut off.
    next_offset: Option<usize>,
    /// Whether the search gave up before it saw every file.
    stopped: bool,
    notes: Vec<String>,
}

impl Found {
    fn into_output(self, nothing: &str) -> ToolOutput {
        let mut text = if self.text.is_empty() {
            nothing.to_string()
        } else {
            self.text
        };
        let mut notes = self.notes;
        if let Some(next) = self.next_offset {
            notes.push(format!("More results: continue with offset={next}"));
        }
        for note in notes {
            text.push_str(&format!("\n\n[{note}]"));
        }
        ToolOutput::success(text).with_data(json!({
            "paths": self.paths,
            "truncated": self.stopped || self.next_offset.is_some(),
        }))
    }
}

fn list_paths(mut walk: Walk, roots: &WorkspaceRoots, window: Window) -> Found {
    let mut results = walk
        .by_ref()
        .filter(|path| real_path_inside(roots, path).is_some())
        .map(|path| path.display().to_string())
        .skip(window.offset);
    let paths: Vec<String> = results.by_ref().take(window.limit).collect();
    let more = results.next().is_some();
    let mut found = Found {
        text: paths.join("\n"),
        next_offset: more.then(|| window.end()),
        paths,
        ..Found::default()
    };
    walk.report(&mut found);
    found
}

struct ContentSearch {
    regex: Regex,
    context: usize,
    window: Window,
    roots: WorkspaceRoots,
    rules: StaticRules,
    agent_id: String,
}

impl ContentSearch {
    fn run(&self, mut walk: Walk) -> Found {
        let mut found = Found::default();
        let (mut read, mut withheld, mut too_large) = (0, 0, 0);
        let mut seen = 0;
        for path in walk.by_ref() {
            let Some(real) = real_path_inside(&self.roots, &path) else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&real) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            if self.rules.withholds_contents(&real, &self.agent_id) {
                withheld += 1;
                continue;
            }
            if meta.len() > MAX_FILE_BYTES {
                too_large += 1;
                continue;
            }
            if read > MAX_TOTAL_BYTES {
                found.stopped = true;
                found.notes.push(format!(
                    "Stopped after reading {} MB; narrow the glob",
                    MAX_TOTAL_BYTES / (1024 * 1024)
                ));
                break;
            }
            read += meta.len();
            if let Some(text) = read_text(&real)
                && !self.search_file(&path, &text, &mut seen, &mut found)
            {
                break;
            }
        }
        walk.report(&mut found);
        if withheld > 0 {
            found.notes.push(format!(
                "{withheld} file(s) not searched: reading them is not allowed"
            ));
        }
        if too_large > 0 {
            found.notes.push(format!(
                "{too_large} file(s) not searched: larger than {} MB",
                MAX_FILE_BYTES / (1024 * 1024)
            ));
        }
        found
    }

    /// Add the matches in one file. `seen` counts matches across files.
    /// Returns `false` once the result is full.
    fn search_file(&self, path: &Path, text: &str, seen: &mut usize, found: &mut Found) -> bool {
        let lines: Vec<&str> = text.lines().collect();
        let mut printed_to = 0;
        let mut in_file = false;
        for (index, _) in lines
            .iter()
            .enumerate()
            .filter(|(_, line)| self.regex.is_match(line))
        {
            if *seen < self.window.offset {
                *seen += 1;
                continue;
            }
            if *seen == self.window.end() || found.text.len() >= MAX_OUTPUT_BYTES {
                found.next_offset = Some(*seen);
                return false;
            }
            *seen += 1;
            if !in_file {
                in_file = true;
                if !found.text.is_empty() {
                    found.text.push_str("\n\n");
                }
                let path = path.display().to_string();
                found.text.push_str(&path);
                found.paths.push(path);
            }
            let from = index.saturating_sub(self.context).max(printed_to);
            let to = (index + self.context + 1).min(lines.len());
            if self.context > 0 && printed_to > 0 && from > printed_to {
                found.text.push_str("\n--");
            }
            // A line already shown as context stays as it is.
            for (number, line) in lines.iter().enumerate().take(to).skip(from) {
                let (mark, at) = match self.regex.find(line) {
                    Some(hit) => (':', hit.start()),
                    None => ('-', 0),
                };
                found
                    .text
                    .push_str(&format!("\n{}{mark}{}", number + 1, cut_line(line, at)));
            }
            printed_to = printed_to.max(to);
        }
        true
    }
}

/// At most [`MAX_LINE_CHARS`] characters of `line`, including byte `at`.
fn cut_line(line: &str, at: usize) -> String {
    let before = line[..at].chars().count();
    let skip = if before < MAX_LINE_CHARS - LINE_LEAD_CHARS {
        0
    } else {
        before - LINE_LEAD_CHARS
    };
    let mut chars = line.chars().skip(skip);
    let kept: String = chars.by_ref().take(MAX_LINE_CHARS).collect();
    let start = if skip > 0 { "…" } else { "" };
    let end = if chars.next().is_some() { "…" } else { "" };
    format!("{start}{kept}{end}")
}

/// The text of `path`, or `None` when it is unreadable or binary.
fn read_text(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.iter().take(BINARY_PROBE_BYTES).any(|b| *b == 0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The resolved `path`, if it lies inside the roots.
fn real_path_inside(roots: &WorkspaceRoots, path: &Path) -> Option<PathBuf> {
    resolve_real_path(&path.to_string_lossy(), None)
        .ok()
        .filter(|real| roots.contains(real))
}
