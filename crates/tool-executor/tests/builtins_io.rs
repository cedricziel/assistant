//! Coverage tests for file/memory builtins.
//!
//! Each tool is exercised end-to-end through `ToolHandler::run` to
//! lift `crates/tool-executor/src/builtins/*.rs` above the 80% line
//! coverage floor. The handlers are constructed directly (most don't
//! need a `StorageLayer`); a few that do are skipped here in favour
//! of inline tests in their own modules.

use std::collections::HashMap;

use assistant_core::permission::StaticRules;
use assistant_core::types::conversation::{ExecutionContext, Interface};
use assistant_core::types::permissions::PermissionsConfig;
use assistant_core::{ToolHandler, ToolOutput};
use assistant_tool_executor::builtins::file_edit::FileEditHandler;
use assistant_tool_executor::builtins::file_read::FileReadHandler;
use assistant_tool_executor::builtins::file_search::FileSearchHandler;
use assistant_tool_executor::builtins::file_write::FileWriteHandler;
use serde_json::json;
use tempfile::TempDir;

fn ctx() -> ExecutionContext {
    ExecutionContext {
        conversation_id: uuid::Uuid::new_v4(),
        agent_id: "default".into(),
        turn: 0,
        interface: Interface::Cli,
        interactive: false,
        run_id: None,
        allowed_tools: None,
        depth: 0,
        user_id: None,
        org_id: None,
        space_id: None,
    }
}

fn params(pairs: &[(&str, serde_json::Value)]) -> HashMap<String, serde_json::Value> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

// ── file_read ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn file_read_returns_text_content() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("hello.txt");
    tokio::fs::write(&path, "hello world").await.unwrap();

    let handler =
        FileReadHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let out = handler
        .run(params(&[("path", json!(path.to_string_lossy()))]), &ctx())
        .await
        .unwrap();
    assert!(out.success);
    assert!(out.content.contains("hello world"));
}

#[tokio::test]
async fn file_read_missing_path_returns_error() {
    let handler = FileReadHandler::new();
    let out = handler.run(params(&[]), &ctx()).await.unwrap();
    assert!(!out.success);
    assert!(out.content.contains("path"));
}

#[tokio::test]
async fn file_read_nonexistent_file_returns_error() {
    let dir = TempDir::new().unwrap();
    let handler =
        FileReadHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let missing = dir.path().join("no-such-file");
    let out = handler
        .run(
            params(&[("path", json!(missing.to_string_lossy()))]),
            &ctx(),
        )
        .await
        .unwrap();
    assert!(!out.success);
    assert!(out.content.contains("Failed to read"));
}

/// Run `file-read` on a file holding `content`.
async fn read(content: &[u8], args: &[(&str, serde_json::Value)]) -> String {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.txt");
    tokio::fs::write(&path, content).await.unwrap();
    let handler =
        FileReadHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let mut args = params(args);
    args.insert("path".into(), json!(path.to_string_lossy()));
    let out = handler.run(args, &ctx()).await.unwrap();
    assert!(out.success, "{}", out.content);
    let (_header, body) = out.content.split_once("\n\n").unwrap();
    body.to_string()
}

#[tokio::test]
async fn file_read_numbers_lines() {
    assert_eq!(read(b"one\ntwo\n", &[]).await, "1|one\n2|two");
}

#[tokio::test]
async fn file_read_pages_by_line_and_names_the_next_offset() {
    let body = read(
        b"a\nb\nc\nd\n",
        &[("offset", json!(2)), ("limit", json!(2))],
    )
    .await;
    assert_eq!(body, "2|b\n3|c\n\n[Lines 2-3 of 4. Continue with offset=4]");
}

#[tokio::test]
async fn file_read_negative_offset_reads_the_tail() {
    let body = read(b"a\nb\nc", &[("offset", json!(-2))]).await;
    assert_eq!(body, "2|b\n3|c\n\n[Lines 2-3 of 3]");
}

#[tokio::test]
async fn file_read_offset_past_the_end_says_so() {
    let body = read(b"a\nb\n", &[("offset", json!(9))]).await;
    assert_eq!(body, "[No line 9: the file has 2 lines]");
}

#[tokio::test]
async fn file_read_empty_file() {
    assert_eq!(read(b"", &[]).await, "[Empty file]");
}

#[tokio::test]
async fn file_read_stops_at_the_size_budget_on_a_line_boundary() {
    let line = "x".repeat(9_999);
    let content = format!("{line}\n").repeat(5);
    let body = read(content.as_bytes(), &[]).await;
    assert!(body.contains("4|"), "four lines fit in 40,000 bytes");
    assert!(!body.contains("5|"));
    assert!(body.ends_with("[Lines 1-4 of 5. Continue with offset=5]"));
}

#[tokio::test]
async fn file_read_cuts_a_line_longer_than_the_budget() {
    let content = format!("{}\nnext\n", "é".repeat(30_000));
    let body = read(content.as_bytes(), &[]).await;
    assert_eq!(body.matches('é').count(), 20_000);
    assert!(!body.contains('\u{fffd}'), "cut on a character boundary");
    assert!(
        body.ends_with(
            "[Lines 1-1 of 2. Line 1 was cut at 40000 bytes and its rest cannot be read \
             with this tool. Continue with offset=2]"
        ),
        "{}",
        &body[body.len() - 120..]
    );
}

#[tokio::test]
async fn file_read_returns_a_line_that_just_fits_the_budget() {
    let line = "x".repeat(40_000);
    let body = read(format!("{line}\n").as_bytes(), &[]).await;
    assert_eq!(body, format!("1|{line}"));
}

#[tokio::test]
async fn file_read_refuses_a_binary_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a.bin");
    std::fs::write(&path, b"\0binary").unwrap();
    let out = FileReadHandler::new()
        .with_extra_roots(vec![dir.path().to_string_lossy().into_owned()])
        .run(params(&[("path", json!(path.to_string_lossy()))]), &ctx())
        .await
        .unwrap();
    assert!(!out.success);
    assert!(out.content.contains("binary"), "{}", out.content);
}

// ── file_write ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn file_write_creates_file_with_content() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("out.txt");

    let handler =
        FileWriteHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let out = handler
        .run(
            params(&[
                ("path", json!(path.to_string_lossy())),
                ("content", json!("hello")),
            ]),
            &ctx(),
        )
        .await
        .unwrap();
    assert!(out.success, "{}", out.content);
    let written = tokio::fs::read_to_string(&path).await.unwrap();
    assert_eq!(written, "hello");
}

#[tokio::test]
async fn file_write_missing_required_returns_error() {
    let handler = FileWriteHandler::new();
    // No params at all.
    let out = handler.run(params(&[]), &ctx()).await.unwrap();
    assert!(!out.success);
}

// ── file_edit ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn file_edit_replaces_matching_text() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.md");
    tokio::fs::write(&path, "alpha bravo charlie")
        .await
        .unwrap();

    let handler =
        FileEditHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let out = handler
        .run(
            params(&[
                ("path", json!(path.to_string_lossy())),
                (
                    "edits",
                    json!([{"old_string": "bravo", "new_string": "BRAVO"}]),
                ),
            ]),
            &ctx(),
        )
        .await
        .unwrap();
    assert!(out.success, "{}", out.content);
    let body = tokio::fs::read_to_string(&path).await.unwrap();
    assert_eq!(body, "alpha BRAVO charlie");
}

#[tokio::test]
async fn file_edit_missing_match_returns_error_output() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.md");
    tokio::fs::write(&path, "alpha bravo").await.unwrap();

    let handler =
        FileEditHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let out = handler
        .run(
            params(&[
                ("path", json!(path.to_string_lossy())),
                (
                    "edits",
                    json!([{"old_string": "ZEBRA", "new_string": "ZULU"}]),
                ),
            ]),
            &ctx(),
        )
        .await
        .unwrap();
    assert!(!out.success);
}

/// Run `file-edit` on a file holding `content`; returns the output and the
/// file's content afterwards.
async fn edit(content: &str, args: &[(&str, serde_json::Value)]) -> (ToolOutput, String) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.md");
    tokio::fs::write(&path, content).await.unwrap();
    let handler =
        FileEditHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let mut args = params(args);
    args.insert("path".into(), json!(path.to_string_lossy()));
    let out = handler.run(args, &ctx()).await.unwrap();
    (out, tokio::fs::read_to_string(&path).await.unwrap())
}

#[tokio::test]
async fn file_edit_rejects_an_ambiguous_match() {
    for (content, old) in [("x = 1\nx = 1\n", "x = 1"), ("banana", "ana")] {
        let edits = json!([{"old_string": old, "new_string": "y"}]);
        let (out, body) = edit(content, &[("edits", edits)]).await;
        assert!(!out.success, "{old:?} is ambiguous in {content:?}");
        assert!(out.content.contains("more than once"), "{}", out.content);
        assert_eq!(body, content, "the file must be untouched");
    }
}

#[tokio::test]
async fn file_edit_replace_all_changes_every_match() {
    let (out, body) = edit(
        "x = 1\nx = 1\n",
        &[(
            "edits",
            json!([{"old_string": "x = 1", "new_string": "x = 2", "replace_all": true}]),
        )],
    )
    .await;
    assert!(out.success, "{}", out.content);
    assert_eq!(body, "x = 2\nx = 2\n");
}

#[tokio::test]
async fn file_edit_applies_a_batch_in_order() {
    let (out, body) = edit(
        "alpha bravo",
        &[(
            "edits",
            json!([
                {"old_string": "alpha", "new_string": "one"},
                {"old_string": "one bravo", "new_string": "one two"},
            ]),
        )],
    )
    .await;
    assert!(out.success, "{}", out.content);
    assert_eq!(body, "one two");
}

#[tokio::test]
async fn file_edit_batch_writes_nothing_when_one_edit_fails() {
    let (out, body) = edit(
        "alpha bravo",
        &[(
            "edits",
            json!([
                {"old_string": "alpha", "new_string": "one"},
                {"old_string": "zebra", "new_string": "two"},
            ]),
        )],
    )
    .await;
    assert!(!out.success);
    assert!(out.content.contains("edits[1]"), "{}", out.content);
    assert_eq!(body, "alpha bravo");
}

#[tokio::test]
async fn file_edit_rejects_malformed_edits() {
    for edits in [
        json!([]),
        json!("x"),
        json!([{"old_string": "", "new_string": "x"}]),
        json!([{"old_string": "alpha"}]),
    ] {
        let (out, body) = edit("alpha", &[("edits", edits.clone())]).await;
        assert!(!out.success, "{edits} was accepted");
        assert_eq!(body, "alpha");
    }
}

#[tokio::test]
async fn file_edit_refuses_to_grow_a_file_without_bound() {
    let grow = json!({"old_string": "a", "new_string": "a".repeat(1000), "replace_all": true});
    let (out, body) = edit("a", &[("edits", json!([grow, grow, grow]))]).await;
    assert!(!out.success);
    assert!(out.content.contains("edits[2]"), "{}", out.content);
    assert_eq!(body, "a");
}

// ── file_search ────────────────────────────────────────────────────────────

#[tokio::test]
async fn file_search_finds_matching_files() {
    let dir = TempDir::new().unwrap();
    tokio::fs::write(dir.path().join("a.txt"), "1")
        .await
        .unwrap();
    tokio::fs::write(dir.path().join("b.txt"), "2")
        .await
        .unwrap();
    tokio::fs::write(dir.path().join("c.md"), "3")
        .await
        .unwrap();

    let handler =
        FileSearchHandler::new().with_extra_roots(vec![dir.path().to_string_lossy().into_owned()]);
    let pattern = format!("{}/*.txt", dir.path().to_string_lossy());
    let out = handler
        .run(params(&[("glob", json!(pattern))]), &ctx())
        .await
        .unwrap();
    assert!(out.success, "{}", out.content);
    assert!(out.content.contains("a.txt"));
    assert!(out.content.contains("b.txt"));
    assert!(!out.content.contains("c.md"));
}

#[tokio::test]
async fn file_search_missing_glob_returns_error() {
    let handler = FileSearchHandler::new();
    let out = handler.run(params(&[]), &ctx()).await.unwrap();
    assert!(!out.success);
}

/// Search a directory holding `files` with `args`; the glob is `**/*` in it.
async fn search(
    files: &[(&str, &str)],
    rules: StaticRules,
    args: &[(&str, serde_json::Value)],
) -> String {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (name, content) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let root = root.to_string_lossy().into_owned();
    let handler = FileSearchHandler::new()
        .with_extra_roots(vec![root.clone()])
        .with_rules(rules);
    let mut args = params(args);
    args.insert("glob".into(), json!(format!("{root}/**/*")));
    let out = handler.run(args, &ctx()).await.unwrap();
    assert!(out.success, "{}", out.content);
    out.content.replace(&format!("{root}/"), "")
}

#[tokio::test]
async fn file_search_returns_matching_lines_by_file() {
    let found = search(
        &[
            ("a.txt", "one\nTODO x\nthree\n"),
            ("b.txt", "nothing\n"),
            ("sub/c.txt", "TODO y\n"),
        ],
        StaticRules::default(),
        &[("regex", json!("TODO \\w"))],
    )
    .await;
    assert_eq!(found, "a.txt\n2:TODO x\n\nsub/c.txt\n1:TODO y");
}

#[tokio::test]
async fn file_search_shows_context_once() {
    let found = search(
        &[("a.txt", "1\nhit\nhit\n4\n5\n6\nhit\n")],
        StaticRules::default(),
        &[("regex", json!("hit")), ("context", json!(1))],
    )
    .await;
    assert_eq!(found, "a.txt\n1-1\n2:hit\n3:hit\n4-4\n--\n6-6\n7:hit");
}

#[tokio::test]
async fn file_search_pages_through_matches_and_paths() {
    let files = [("a.txt", "x\nx\n"), ("b.txt", "x\n")];
    for (args, expected) in [
        (
            vec![("regex", json!("x")), ("limit", json!(2))],
            "a.txt\n1:x\n2:x\n\n[More results: continue with offset=2]",
        ),
        (
            vec![
                ("regex", json!("x")),
                ("limit", json!(2)),
                ("offset", json!(2)),
            ],
            "b.txt\n1:x",
        ),
        (
            vec![("limit", json!(1))],
            "a.txt\n\n[More results: continue with offset=1]",
        ),
        (vec![("limit", json!(1)), ("offset", json!(1))], "b.txt"),
    ] {
        assert_eq!(
            search(&files, StaticRules::default(), &args).await,
            expected
        );
    }
}

#[tokio::test]
async fn file_search_skips_binary_files() {
    let found = search(
        &[("a.bin", "\0hit")],
        StaticRules::default(),
        &[("regex", json!("hit"))],
    )
    .await;
    assert!(found.starts_with("No match"), "{found}");
}

#[tokio::test]
async fn file_search_withholds_files_that_rules_keep_from_file_read() {
    let files = [
        ("open.txt", "secret 1"),
        (".ssh/id_rsa", "secret 2"),
        ("private/a.txt", "secret 3"),
        ("asked/b.txt", "secret 4"),
    ];
    let rules = StaticRules::from_config(&PermissionsConfig {
        deny: vec!["file-read(*/private/*)".parse().unwrap()],
        ask: vec!["file-read(*/asked/*)".parse().unwrap()],
        ..Default::default()
    });
    let found = search(&files, rules, &[("regex", json!("secret"))]).await;
    assert_eq!(
        found,
        "open.txt\n1:secret 1\n\n[3 file(s) not searched: reading them is not allowed]"
    );
}

#[tokio::test]
async fn file_search_rejects_an_invalid_regex() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    let out = FileSearchHandler::new()
        .with_extra_roots(vec![root.clone()])
        .run(
            params(&[("glob", json!(format!("{root}/*"))), ("regex", json!("("))]),
            &ctx(),
        )
        .await
        .unwrap();
    assert!(!out.success);
    assert!(out.content.starts_with("Invalid regex"), "{}", out.content);
}

#[cfg(unix)]
#[tokio::test]
async fn file_search_does_not_enter_symlinked_directories() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("a.txt"), "hit").unwrap();
    std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
    let root = root.to_string_lossy().into_owned();
    let handler = FileSearchHandler::new().with_extra_roots(vec![root.clone()]);
    let glob = ("glob", json!(format!("{root}/**/*.txt")));
    for args in [vec![glob.clone()], vec![glob, ("regex", json!("hit"))]] {
        let out = handler.run(params(&args), &ctx()).await.unwrap();
        let data = out.data.unwrap();
        assert_eq!(data["paths"], json!([format!("{root}/a.txt")]));
    }
}

#[tokio::test]
async fn file_search_matches_names_like_a_shell() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for name in ["a.rs", "sub/b.rs", "sub/deep/c.rs", "sub/d.md"] {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    let root = root.to_string_lossy().into_owned();
    let handler = FileSearchHandler::new().with_extra_roots(vec![root.clone()]);
    for (glob, expected) in [
        ("*.rs", "a.rs"),
        ("*/*.rs", "sub/b.rs"),
        ("**/*.rs", "a.rs\nsub/b.rs\nsub/deep/c.rs"),
        ("sub/**/*.rs", "sub/b.rs\nsub/deep/c.rs"),
        ("sub/d.md", "sub/d.md"),
        ("sub", "sub"),
    ] {
        let args = params(&[("glob", json!(format!("{root}/{glob}")))]);
        let out = handler.run(args, &ctx()).await.unwrap();
        assert_eq!(out.content.replace(&format!("{root}/"), ""), expected);
    }
}

#[tokio::test]
async fn file_search_shows_the_match_in_a_long_line() {
    let line = format!("{}needle{}", "x".repeat(5_000), "y".repeat(5_000));
    let found = search(
        &[("a.js", &line)],
        StaticRules::default(),
        &[("regex", json!("needle"))],
    )
    .await;
    assert!(found.contains("needle"), "{found}");
    assert!(found.len() < 1_000, "{} bytes", found.len());
}

#[tokio::test]
async fn file_search_accepts_extreme_windows() {
    let files = [("a.txt", "x\nx\nx\n")];
    let found = search(
        &files,
        StaticRules::default(),
        &[
            ("regex", json!("x")),
            ("offset", json!(1)),
            ("limit", json!(u64::MAX)),
        ],
    )
    .await;
    assert_eq!(found, "a.txt\n2:x\n3:x");

    let past = [("regex", json!("x")), ("offset", json!(50))];
    let found = search(&files, StaticRules::default(), &past).await;
    assert_eq!(found, "No results at offset 50");
}
