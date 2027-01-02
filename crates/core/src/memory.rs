//! Persistent markdown-based memory for the assistant.
//!
//! Reads AGENTS.md, SOUL.md, IDENTITY.md, USER.md, TOOLS.md, and MEMORY.md
//! from disk and builds the dynamic system prompt prefix.  If any file is
//! missing, a sensible default is written on first use via `ensure_defaults()`.
//!
//! Additionally manages BOOTSTRAP.md (first-run onboarding, self-deleting),
//! HEARTBEAT.md (periodic task checklist), and BOOT.md (per-session startup
//! hook).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use tracing::{debug, warn};

use crate::clock::{Clock, SystemClock};

use crate::context::runtime_agent_root;
use crate::home::expand_tilde;
use crate::types::agent::OrgConfig;
use crate::types::features::MemoryConfig;

/// Maximum characters per individual memory file included in the system prompt.
const BOOTSTRAP_MAX_CHARS_PER_FILE: usize = 20_000;
/// Maximum total characters across all memory sections in the system prompt.
const BOOTSTRAP_MAX_CHARS_TOTAL: usize = 150_000;

// -- Default templates (embedded at compile time from crates/core/templates/) --

const DEFAULT_AGENTS: &str = include_str!("../templates/AGENTS.md");
const DEFAULT_SOUL: &str = include_str!("../templates/SOUL.md");
const DEFAULT_IDENTITY: &str = include_str!("../templates/IDENTITY.md");
const DEFAULT_USER: &str = include_str!("../templates/USER.md");
const DEFAULT_MEMORY: &str = include_str!("../templates/MEMORY.md");
const DEFAULT_TOOLS: &str = include_str!("../templates/TOOLS.md");
const DEFAULT_BOOTSTRAP: &str = include_str!("../templates/BOOTSTRAP.md");
const DEFAULT_HEARTBEAT: &str = include_str!("../templates/HEARTBEAT.md");
const DEFAULT_BOOT: &str = include_str!("../templates/BOOT.md");

/// Placeholder used in the default IDENTITY.md for unfilled fields and
/// referenced in the system-prompt footer so both stay in sync.
const IDENTITY_PLACEHOLDER: &str = "(not set)";

/// Loads and manages the assistant's persistent markdown memory files.
pub struct MemoryLoader {
    agents_path: PathBuf,
    soul_path: PathBuf,
    identity_path: PathBuf,
    user_path: PathBuf,
    tools_path: PathBuf,
    memory_path: PathBuf,
    notes_dir: PathBuf,
    bootstrap_path: PathBuf,
    heartbeat_path: PathBuf,
    boot_path: PathBuf,
    enabled: bool,
}

impl MemoryLoader {
    /// Create a MemoryLoader from the assistant configuration.
    pub fn new(config: &OrgConfig) -> Self {
        Self::from_memory_config(&config.memory)
    }

    /// Create a MemoryLoader directly from a `MemoryConfig` (useful when you
    /// don't have the full `OrgConfig` available).
    ///
    /// A file the config leaves unset lives under the runtime agent root.
    /// Without that root there is nowhere to keep it, so memory is disabled.
    pub fn from_memory_config(mem: &MemoryConfig) -> Self {
        let base = base_dir();
        let base = base.as_deref();
        let mut complete = true;
        let mut path = |configured: &Option<String>, name: &str| {
            resolve(configured, base, name).unwrap_or_else(|| {
                complete = false;
                PathBuf::new()
            })
        };
        let agents_path = path(&mem.agents_path, "AGENTS.md");
        let soul_path = path(&mem.soul_path, "SOUL.md");
        let identity_path = path(&mem.identity_path, "IDENTITY.md");
        let user_path = path(&mem.user_path, "USER.md");
        let tools_path = path(&mem.tools_path, "TOOLS.md");
        let memory_path = path(&mem.memory_path, "MEMORY.md");
        let notes_dir = path(&mem.notes_dir, "memory");
        let bootstrap_path = path(&mem.bootstrap_path, "BOOTSTRAP.md");
        let heartbeat_path = path(&mem.heartbeat_path, "HEARTBEAT.md");
        let boot_path = path(&mem.boot_path, "BOOT.md");
        Self {
            agents_path,
            soul_path,
            identity_path,
            user_path,
            tools_path,
            memory_path,
            notes_dir,
            bootstrap_path,
            heartbeat_path,
            boot_path,
            enabled: mem.enabled && complete,
        }
    }

    /// Write default files to disk if they do not exist yet.
    ///
    /// BOOTSTRAP.md is only written on genuinely fresh installs (when SOUL.md
    /// does not already exist).  This prevents existing users from getting an
    /// unexpected onboarding prompt after an upgrade.
    pub fn ensure_defaults(&self) {
        if !self.enabled {
            return;
        }
        // Detect fresh install before write_default creates the files.
        let fresh_install = !self.soul_path.exists();

        write_default(&self.agents_path, DEFAULT_AGENTS);
        write_default(&self.soul_path, DEFAULT_SOUL);
        write_default(&self.identity_path, DEFAULT_IDENTITY);
        write_default(&self.user_path, DEFAULT_USER);
        write_default(&self.tools_path, DEFAULT_TOOLS);
        write_default(&self.memory_path, DEFAULT_MEMORY);
        write_default(&self.heartbeat_path, DEFAULT_HEARTBEAT);
        write_default(&self.boot_path, DEFAULT_BOOT);

        // Only seed the onboarding script on fresh installs.
        if fresh_install {
            write_default(&self.bootstrap_path, DEFAULT_BOOTSTRAP);
        }
    }

    /// Build the dynamic system prompt from the memory files.
    ///
    /// Load order:
    ///   BOOTSTRAP (if present) → AGENTS → SOUL → IDENTITY → USER → TOOLS →
    ///   MEMORY → Daily notes (today + yesterday) → Footer
    ///
    /// BOOTSTRAP.md is only included when it exists on disk — the agent is
    /// instructed to delete it after completing onboarding, so it naturally
    /// drops out of the prompt after the first session.
    ///
    /// Each file is capped at [`BOOTSTRAP_MAX_CHARS_PER_FILE`] characters, and
    /// the total assembled prompt is capped at [`BOOTSTRAP_MAX_CHARS_TOTAL`].
    /// Files that do not exist are skipped silently.
    pub fn load_system_prompt(&self) -> String {
        if !self.enabled {
            return "You are a helpful AI assistant.".to_string();
        }

        let mut parts: Vec<String> = Vec::new();
        let mut total_chars: usize = 0;

        // Bootstrap goes first (only present on first run).
        if self.bootstrap_path.exists()
            && let Some(section) =
                self.read_section("Bootstrap", &self.bootstrap_path, &mut total_chars)
        {
            parts.push(section);
        }

        // Core memory files in load order.
        for (label, path) in [
            ("Agents", &self.agents_path),
            ("Soul", &self.soul_path),
            ("Identity", &self.identity_path),
            ("User", &self.user_path),
            ("Tools", &self.tools_path),
            ("Memory", &self.memory_path),
        ] {
            if let Some(section) = self.read_section(label, path, &mut total_chars) {
                parts.push(section);
            }
        }

        // Add current date/time context for task scheduling and time-aware responses.
        let now = SystemClock.now().with_timezone(&chrono::Local);
        let weekday = now.format("%A").to_string();
        let month = now.format("%B").to_string();
        let day = now.format("%d").to_string();
        let year = now.format("%Y").to_string();
        let time_context = format!(
            "## Current Context\nCurrent date and time: {} ({}, {} {}, {})\n",
            now.format("%Y-%m-%d %H:%M:%S %:z"),
            weekday,
            month,
            day.trim_start_matches('0'),
            year
        );
        total_chars += time_context.len();
        parts.push(time_context);

        // Inject today's and yesterday's daily notes (same size caps apply).
        if total_chars < BOOTSTRAP_MAX_CHARS_TOTAL {
            for note_section in self.load_daily_notes() {
                if total_chars >= BOOTSTRAP_MAX_CHARS_TOTAL {
                    break;
                }
                let remaining = BOOTSTRAP_MAX_CHARS_TOTAL - total_chars;
                let section = if note_section.len() > remaining {
                    truncated(&note_section, remaining)
                } else {
                    note_section
                };
                total_chars += section.len();
                parts.push(section);
            }
        }

        // Append a "Memory file locations" footer so the model knows where to write.
        let placeholder = IDENTITY_PLACEHOLDER;
        let footer = format!(
            "## Memory file locations\n\
            - Soul: {}\n\
            - Identity: {}\n\
            - User: {}\n\
            - Tools: {}\n\
            - Memory: {}\n\
            - Daily notes dir: {}\n\n\
            ## How to read memory\n\
            Use the `memory` tool; one call takes several operations.\n\
            - Read a file → `read` with target=soul|identity|user|tools|memory|notes/YYYY-MM-DD\n\
            - Search across all memory → `search` with a natural language query\n\n\
            ## How to write memory\n\
            - `file-write` — full file replace. Use for IDENTITY.md (its fields start as `{placeholder}`), \
for USER.md sections marked with `_(optional)_`, or any time you are rewriting a file from scratch.\n\
            - `file-edit` — exact search-and-replace. Use only when you know the precise existing text. \
Read the file first with `memory` if unsure what text is there.\n\
            **IDENTITY.md tip:** its fields default to `{placeholder}` — use `file-write` to set them all at once.\n\
            - `memory` `append` — add to the end of a file. Use it for daily notes: target \
notes/YYYY-MM-DD.",
            self.soul_path.display(),
            self.identity_path.display(),
            self.user_path.display(),
            self.tools_path.display(),
            self.memory_path.display(),
            self.notes_dir.display(),
        );
        parts.push(footer);

        if parts.is_empty() {
            "You are a helpful AI assistant.".to_string()
        } else {
            parts.join("\n\n---\n\n")
        }
    }

    /// Read a single memory file into a prompt section, respecting per-file and
    /// total character caps.  Returns `None` if the file is missing, empty, or
    /// the total cap has been reached.
    fn read_section(&self, label: &str, path: &Path, total_chars: &mut usize) -> Option<String> {
        if *total_chars >= BOOTSTRAP_MAX_CHARS_TOTAL {
            debug!(label, "Total memory cap reached, skipping remaining files");
            return None;
        }
        match fs::read_to_string(path) {
            Ok(content) if !content.trim().is_empty() => {
                debug!(file = %path.display(), label, "Loaded memory file");
                let trimmed = content.trim();
                let section = if trimmed.len() > BOOTSTRAP_MAX_CHARS_PER_FILE {
                    warn!(
                        file = %path.display(),
                        chars = trimmed.len(),
                        cap = BOOTSTRAP_MAX_CHARS_PER_FILE,
                        "Memory file truncated"
                    );
                    truncated(trimmed, BOOTSTRAP_MAX_CHARS_PER_FILE)
                } else {
                    trimmed.to_string()
                };
                // Enforce total cap: only include if it fits (possibly partially).
                let remaining = BOOTSTRAP_MAX_CHARS_TOTAL - *total_chars;
                let section = if section.len() > remaining {
                    truncated(&section, remaining)
                } else {
                    section
                };
                *total_chars += section.len();
                Some(section)
            }
            Ok(_) => {
                debug!(file = %path.display(), label, "Memory file is empty, skipping");
                None
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                debug!(file = %path.display(), label, "Memory file not found, skipping");
                None
            }
            Err(e) => {
                warn!(file = %path.display(), error = %e, "Failed to read memory file");
                None
            }
        }
    }

    /// Load today's and yesterday's daily notes files.
    ///
    /// Returns a list of formatted sections ready to include in the system prompt.
    /// Files that do not exist are silently skipped.
    fn load_daily_notes(&self) -> Vec<String> {
        let today = SystemClock.now().with_timezone(&chrono::Local);
        let yesterday = today - chrono::Duration::days(1);

        let mut sections = Vec::new();
        for (label_date, dt) in [
            (today.format("%Y-%m-%d").to_string(), today),
            (yesterday.format("%Y-%m-%d").to_string(), yesterday),
        ] {
            let path = self.notes_dir.join(format!("{label_date}.md"));
            match fs::read_to_string(&path) {
                Ok(content) if !content.trim().is_empty() => {
                    debug!(file = %path.display(), "Loaded daily notes");
                    let trimmed = content.trim();
                    let body = if trimmed.len() > BOOTSTRAP_MAX_CHARS_PER_FILE {
                        warn!(
                            file = %path.display(),
                            chars = trimmed.len(),
                            cap = BOOTSTRAP_MAX_CHARS_PER_FILE,
                            "Daily notes truncated"
                        );
                        truncated(trimmed, BOOTSTRAP_MAX_CHARS_PER_FILE)
                    } else {
                        trimmed.to_string()
                    };
                    sections.push(format!(
                        "## Daily notes: {}\n{}",
                        dt.format("%Y-%m-%d"),
                        body
                    ));
                }
                Ok(_) => {
                    debug!(file = %path.display(), "Daily notes file is empty, skipping");
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    debug!(file = %path.display(), "Daily notes file not found, skipping");
                }
                Err(e) => {
                    warn!(file = %path.display(), error = %e, "Failed to read daily notes");
                }
            }
        }
        sections
    }

    /// Return the path to today's daily notes file (notes_dir/YYYY-MM-DD.md).
    pub fn daily_notes_path(&self) -> PathBuf {
        let date = SystemClock
            .now()
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string();
        self.notes_dir.join(format!("{date}.md"))
    }

    /// Append a timestamped note to today's daily notes file.
    pub fn append_daily_note(&self, category: Option<&str>, note: &str) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        fs::create_dir_all(&self.notes_dir)?;
        let path = self.daily_notes_path();
        let timestamp = SystemClock
            .now()
            .with_timezone(&chrono::Local)
            .format("%H:%M")
            .to_string();
        let header = match category {
            Some(c) => format!("## {timestamp} [{c}]"),
            None => format!("## {timestamp}"),
        };
        use std::io::Write;
        // Open (or create) the file before checking its size to avoid a TOCTOU
        // race between path.exists() and the subsequent open.
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        // Prepend a blank line only when appending to an existing non-empty file.
        let entry = if file.metadata()?.len() > 0 {
            format!("\n{header}\n{note}\n")
        } else {
            format!("{header}\n{note}\n")
        };
        file.write_all(entry.as_bytes())?;
        Ok(())
    }

    // -- Path accessors -------------------------------------------------------

    /// Return the path to SOUL.md.
    pub fn soul_path(&self) -> &Path {
        &self.soul_path
    }
    /// Return the path to IDENTITY.md.
    pub fn identity_path(&self) -> &Path {
        &self.identity_path
    }
    /// Return the path to USER.md.
    pub fn user_path(&self) -> &Path {
        &self.user_path
    }
    /// Return the path to TOOLS.md.
    pub fn tools_path(&self) -> &Path {
        &self.tools_path
    }
    /// Return the path to MEMORY.md.
    pub fn memory_path(&self) -> &Path {
        &self.memory_path
    }
    /// Return the path to the daily notes directory.
    pub fn notes_dir_path(&self) -> &Path {
        &self.notes_dir
    }
    /// Return the path to HEARTBEAT.md (used by the scheduler).
    pub fn heartbeat_path(&self) -> &Path {
        &self.heartbeat_path
    }
    /// Return the path to BOOT.md (per-session startup hook).
    pub fn boot_path(&self) -> &Path {
        &self.boot_path
    }

    /// Update a named memory file (append or replace).
    pub fn update_file(&self, target: &str, content: &str, mode: &str) -> Result<PathBuf> {
        let path = match target {
            "soul" => &self.soul_path,
            "identity" => &self.identity_path,
            "user" => &self.user_path,
            "tools" => &self.tools_path,
            "memory" => &self.memory_path,
            _ => anyhow::bail!("Unknown target: {target}"),
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        match mode {
            "replace" => fs::write(path, content)?,
            "append" => {
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)?;
                writeln!(file, "\n{content}")?;
            }
            other => {
                anyhow::bail!("Unknown mode: {other} (expected \"replace\" or \"append\")");
            }
        }
        Ok(path.clone())
    }

    /// Perform a surgical search-and-replace on a named memory file.
    ///
    /// Reads the file, replaces the first occurrence of `search` with `replace`,
    /// and writes back.  Returns an error if `search` is not found (to prevent
    /// silent corruption).
    pub fn patch_file(&self, target: &str, search: &str, replace: &str) -> Result<PathBuf> {
        let path = match target {
            "soul" => &self.soul_path,
            "identity" => &self.identity_path,
            "user" => &self.user_path,
            "tools" => &self.tools_path,
            "memory" => &self.memory_path,
            _ => anyhow::bail!("Unknown target: {target}"),
        };
        let content = fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("Failed to read {}: {e}", path.display()))?;
        if !content.contains(search) {
            anyhow::bail!(
                "Search text not found in '{}' ({}). No changes made.",
                target,
                path.display()
            );
        }
        let patched = content.replacen(search, replace, 1);
        fs::write(path, &patched)?;
        Ok(path.clone())
    }
}

// -- Helpers -----------------------------------------------------------------

/// The running Persona's directory, as the entry point recorded it with
/// [`crate::set_runtime_agent_root`].
pub fn base_dir() -> Option<PathBuf> {
    runtime_agent_root()
}

/// Resolve a memory file or directory from an optional config override,
/// else `base / name`. `None` when neither is available.
pub fn resolve(opt: &Option<String>, base: Option<&Path>, name: &str) -> Option<PathBuf> {
    match opt {
        Some(p) => Some(expand_tilde(p)),
        None => base.map(|b| b.join(name)),
    }
}

/// The first `max` bytes of `text`, cut at a character boundary and marked.
fn truncated(text: &str, max: usize) -> String {
    format!("{}\n[… truncated]", &text[..text.floor_char_boundary(max)])
}

fn write_default(path: &Path, content: &str) {
    if path.exists() {
        return;
    }
    if let Some(parent) = path.parent()
        && let Err(e) = fs::create_dir_all(parent)
    {
        warn!(path = %parent.display(), error = %e, "Failed to create memory directory");
        return;
    }
    if let Err(e) = fs::write(path, content) {
        warn!(path = %path.display(), error = %e, "Failed to write default memory file");
    } else {
        debug!(path = %path.display(), "Wrote default memory file");
    }
}

/// Remove `<!-- ... -->` HTML comments from a string, strip any lone heading
/// line (e.g. `# Boot`, `# Heartbeat`), and trim whitespace.
///
/// Used by the orchestrator and scheduler to detect whether template files
/// like BOOT.md / HEARTBEAT.md contain actual instructions or are just
/// comment-only placeholders.
pub fn strip_html_comments(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<!--") {
        result.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => {
                // Unterminated comment — drop everything from `<!--` onward.
                rest = "";
                break;
            }
        }
    }
    result.push_str(rest);

    // Strip a lone markdown heading if it's the only non-comment content.
    let trimmed = result.trim();
    if let Some(after_heading) = trimmed.strip_prefix('#') {
        // Consume the rest of the first line (e.g. "# Boot\n").
        let first_line_end = after_heading.find('\n').unwrap_or(after_heading.len());
        let remainder = after_heading[first_line_end..].trim();
        if remainder.is_empty() {
            return String::new();
        }
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loader_without_a_memory_root_is_disabled() {
        // No paths configured and no runtime agent root: nothing to write to.
        let loader = MemoryLoader::from_memory_config(&MemoryConfig::default());
        loader.ensure_defaults();

        assert_eq!(
            loader.load_system_prompt(),
            "You are a helpful AI assistant.",
            "memory falls back to the disabled prompt"
        );
    }

    #[test]
    fn loader_writes_defaults_under_configured_paths() {
        let root = tempdir().unwrap();
        let mut config = crate::types::agent::OrgConfig::default();
        crate::apply_agent_context(&mut config, root.path(), "default");

        MemoryLoader::new(&config).ensure_defaults();

        assert!(root.path().join("agents/default/SOUL.md").exists());
    }

    #[test]
    fn daily_notes_over_the_total_cap_are_cut_between_characters() {
        for padding in ["", "a", "aa"] {
            let root = tempdir().unwrap();
            let mut config = crate::types::agent::OrgConfig::default();
            crate::apply_agent_context(&mut config, root.path(), "default");
            let loader = MemoryLoader::new(&config);
            loader.ensure_defaults();
            let file = "x".repeat(BOOTSTRAP_MAX_CHARS_PER_FILE + 1);
            for path in [
                &loader.bootstrap_path,
                &loader.agents_path,
                &loader.soul_path,
                &loader.identity_path,
                &loader.user_path,
                &loader.tools_path,
                &loader.memory_path,
            ] {
                fs::write(path, &file).unwrap();
            }
            fs::create_dir_all(&loader.notes_dir).unwrap();
            let note = format!("{padding}{}", "€".repeat(6_000));
            fs::write(loader.daily_notes_path(), note).unwrap();

            let prompt = loader.load_system_prompt();

            assert!(
                prompt.contains("€\n[… truncated]"),
                "the note is cut to fit, padding {padding:?}"
            );
        }
    }

    #[test]
    fn strip_comments_empty_input() {
        assert_eq!(strip_html_comments(""), "");
    }

    #[test]
    fn strip_comments_no_comments() {
        assert_eq!(strip_html_comments("hello world"), "hello world");
    }

    #[test]
    fn strip_comments_only_comments() {
        let input = "<!-- this is a comment -->";
        assert_eq!(strip_html_comments(input), "");
    }

    #[test]
    fn strip_comments_heading_plus_comments_is_empty() {
        let input = "# Boot\n\n<!-- just a placeholder -->\n<!-- nothing here -->";
        assert_eq!(strip_html_comments(input), "");
    }

    #[test]
    fn strip_comments_default_heartbeat_template_is_empty() {
        assert_eq!(strip_html_comments(DEFAULT_HEARTBEAT), "");
    }

    #[test]
    fn strip_comments_default_boot_template_is_empty() {
        assert_eq!(strip_html_comments(DEFAULT_BOOT), "");
    }

    #[test]
    fn strip_comments_preserves_real_content() {
        let input = "# Boot\n\n<!-- setup -->\nCheck email and calendar.";
        let result = strip_html_comments(input);
        assert!(
            result.contains("Check email and calendar."),
            "real content must be preserved, got: {result:?}"
        );
        assert!(
            !result.contains("<!--"),
            "comments must be stripped, got: {result:?}"
        );
    }

    #[test]
    fn strip_comments_unterminated_comment_drops_remainder() {
        let input = "before <!-- unterminated";
        assert_eq!(strip_html_comments(input), "before");
    }

    #[test]
    fn strip_comments_multiple_comments() {
        let input = "a <!-- x --> b <!-- y --> c";
        assert_eq!(strip_html_comments(input), "a  b  c");
    }
}
