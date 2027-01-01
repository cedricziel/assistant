//! What a run cannot reach.

mod common;

use std::net::TcpListener;

use assistant_core::CodeStatus;
use common::{run, sandbox};

/// Run `code`, which must fail inside the script.
async fn assert_fails(code: &str) {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(sandbox, code).await;

    assert!(
        matches!(outcome.status, CodeStatus::Failed { .. }),
        "`{code}` was allowed: {outcome:?}"
    );
}

#[tokio::test]
async fn host_files_cannot_be_read_or_written() {
    let workspace = tempfile::tempdir().unwrap();
    let secret = workspace.path().join("notes.md");
    std::fs::write(&secret, "private").unwrap();
    let written = workspace.path().join("written");

    assert_fails("open('/etc/passwd').read()").await;
    assert_fails(&format!("open({secret:?}).read()")).await;
    assert_fails(&format!("open({written:?}, 'w').write('x')")).await;

    assert!(!written.exists());
}

#[tokio::test]
async fn the_mounted_runtime_files_are_read_only() {
    let Some(sandbox) = sandbox() else { return };
    let read = run(sandbox, "open('/python-stdlib/os.py').read()").await;
    assert_eq!(read.status, CodeStatus::Completed, "the mount is there");

    // A writable mount would carry state from one run into the next.
    assert_fails("open('/python-stdlib/os.py', 'a').write('x')").await;
    assert_fails("open('/python-stdlib/sitecustomize.py', 'w').write('x')").await;
    assert_fails("open('/site-packages/added.py', 'w').write('x')").await;
}

#[tokio::test]
async fn no_connection_reaches_a_local_listener() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();

    assert_fails(&format!(
        "import socket\nsocket.create_connection(('127.0.0.1', {port}), timeout=2)"
    ))
    .await;
    assert_fails(&format!(
        "import urllib.request\nurllib.request.urlopen('http://127.0.0.1:{port}/', timeout=2)"
    ))
    .await;

    let accepted = listener.accept();
    assert_eq!(
        accepted.map(|_| ()).map_err(|e| e.kind()),
        Err(std::io::ErrorKind::WouldBlock)
    );
}

#[tokio::test]
async fn the_server_environment_is_not_visible() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(sandbox, "import os\nprint(' '.join(sorted(os.environ)))").await;

    let seen: Vec<&str> = outcome.stdout.split_whitespace().collect();
    // Cargo sets these for the test process, which stands in for the server.
    for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("CARGO")) {
        assert!(!seen.contains(&name.as_str()), "{name} leaked: {seen:?}");
    }
    // Only what the engine sets for its own interpreter.
    assert_eq!(seen, ["PYTHONHOME", "PYTHONPATH", "PYTHONUNBUFFERED"]);
}

#[tokio::test]
async fn processes_cannot_be_started() {
    assert_fails("import subprocess\nsubprocess.run(['ls'])").await;
    assert_fails("import os\nos.system('ls') == 0 or exit(1)").await;
    assert_fails("import os\nos.fork()").await;
}
