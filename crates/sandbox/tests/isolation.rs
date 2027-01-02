//! What a run cannot reach.

mod common;

use std::net::TcpListener;

use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{CodeStatus, ScriptResult};
use common::{load_from, run, sandbox};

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

/// A mount of the host folder would let a script hold more of the host than it
/// may: see `open_listings_of_the_library_are_bounded`.
#[tokio::test]
async fn the_library_is_not_read_from_the_host_during_a_run() {
    let root = tempfile::tempdir().unwrap();
    let Some(sandbox) = load_from(root.path(), &SandboxConfig::default()) else {
        return;
    };
    for entry in std::fs::read_dir(root.path().join("cache/sandbox")).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() != "empty" && entry.file_type().unwrap().is_dir() {
            std::fs::remove_dir_all(entry.path()).unwrap();
        }
    }

    let outcome = run(
        &sandbox,
        "import csv, zoneinfo\nresult = str(zoneinfo.ZoneInfo('Europe/Berlin'))",
    )
    .await;

    assert_eq!(
        outcome.result,
        ScriptResult::Json("Europe/Berlin".into()),
        "{outcome:?}"
    );
}

/// The engine mounts an empty host folder below the library, which a script
/// reaches by descriptor number. Host descriptors are shared with the whole
/// server.
#[tokio::test]
async fn a_script_holds_few_host_files_open() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(
        sandbox,
        "import os\n\
         unbounded = 0\n\
         for mount in range(3, 20):\n\
         \x20   held = []\n\
         \x20   try:\n\
         \x20       while len(held) < 100:\n\
         \x20           held.append(os.open('.', os.O_RDONLY, dir_fd=mount))\n\
         \x20   except OSError:\n\
         \x20       pass\n\
         \x20   unbounded += len(held) == 100\n\
         \x20   for number in held:\n\
         \x20       os.close(number)\n\
         result = unbounded",
    )
    .await;

    // `/data`, `/tmp`, `/python-stdlib` and `/site-packages`, all in memory.
    assert_eq!(outcome.result, ScriptResult::Json(4.into()), "{outcome:?}");
}

#[tokio::test]
async fn the_scratch_folders_are_bounded() {
    let Some(sandbox) = sandbox() else { return };

    // Both are served from one store, so one allowance covers them.
    let outcome = run(
        sandbox,
        "chunk = b'x' * 1_000_000\n\
         with open('/tmp/first', 'wb') as f:\n\
         \x20   f.write(chunk)\n\
         print('one fits')\n\
         with open('/data/rest', 'wb') as f:\n\
         \x20   for _ in range(16):\n\
         \x20       f.write(chunk)",
    )
    .await;
    let many = run(
        sandbox,
        "made = 0\n\
         try:\n\
         \x20   while made < 5000:\n\
         \x20       open(f'/data/{made}', 'w').close()\n\
         \x20       made += 1\n\
         except OSError:\n\
         \x20   pass\n\
         result = made",
    )
    .await;

    assert_eq!(outcome.stdout, "one fits\n", "{outcome:?}");
    let CodeStatus::Failed { traceback } = outcome.status else {
        panic!("17 MB fitted: {outcome:?}");
    };
    assert!(traceback.contains("OSError"), "{traceback}");
    let ScriptResult::Json(made) = &many.result else {
        panic!("no count: {many:?}");
    };
    assert!(
        made.as_u64().is_some_and(|n| (1..=1024).contains(&n)),
        "{made}"
    );
}

#[tokio::test]
async fn the_scratch_folders_are_empty_in_the_next_run() {
    let Some(sandbox) = sandbox() else { return };
    let wrote = run(
        sandbox,
        "open('/data/left', 'w').write('x')\nopen('/tmp/left', 'w').write('x')",
    )
    .await;

    let outcome = run(
        sandbox,
        "import os\nresult = os.listdir('/data') + os.listdir('/tmp')",
    )
    .await;

    assert_eq!(wrote.status, CodeStatus::Completed, "{wrote:?}");
    assert_eq!(outcome.result, ScriptResult::Json(serde_json::json!([])));
}

#[tokio::test]
async fn the_scratch_folders_serve_ordinary_code() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(
        sandbox,
        "import os, tempfile\n\
         with open('/data/f', 'w+') as f:\n\
         \x20   f.write('hello world')\n\
         \x20   f.truncate(5)\n\
         \x20   f.seek(0)\n\
         \x20   shrunk = f.read()\n\
         \x20   f.truncate(7)\n\
         \x20   f.seek(0)\n\
         \x20   grown = f.read()\n\
         with tempfile.TemporaryDirectory() as folder:\n\
         \x20   with tempfile.NamedTemporaryFile('w', dir=folder) as f:\n\
         \x20       f.write('x')\n\
         \x20       f.flush()\n\
         \x20       inside = len(os.listdir(folder))\n\
         result = [shrunk, grown, inside, os.listdir('/tmp')]",
    )
    .await;

    assert_eq!(
        outcome.result,
        ScriptResult::Json(serde_json::json!(["hello", "hello\0\0", 1, []])),
        "{outcome:?}"
    );
}

/// Python lists a folder of the library to import from it.
#[tokio::test]
async fn a_refused_listing_leaves_smaller_ones() {
    let Some(sandbox) = sandbox() else { return };

    let outcome = run(
        sandbox,
        "import os, sys\n\
         for i in range(1000):\n\
         \x20   open(f'/data/{i:04}' + 'n' * 200, 'w').close()\n\
         refused = 0\n\
         for _ in range(1000):\n\
         \x20   try:\n\
         \x20       os.listdir('/data')\n\
         \x20   except OSError:\n\
         \x20       refused += 1\n\
         assert 'wsgiref' not in sys.modules\n\
         import wsgiref.util\n\
         result = refused > 0",
    )
    .await;

    assert_eq!(
        outcome.result,
        ScriptResult::Json(true.into()),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn using_up_the_listings_leaves_them_to_the_next_run() {
    let Some(sandbox) = sandbox() else { return };
    let used_up = run(
        sandbox,
        "import os\nwhile True: os.listdir('/python-stdlib')",
    )
    .await;

    let next = run(
        sandbox,
        "import os\nresult = len(os.listdir('/python-stdlib')) > 100",
    )
    .await;

    let CodeStatus::Failed { traceback } = used_up.status else {
        panic!("nothing stopped it: {used_up:?}");
    };
    assert!(traceback.contains("OSError"), "{traceback}");
    assert_eq!(next.result, ScriptResult::Json(true.into()), "{next:?}");
}

#[tokio::test]
async fn the_scratch_folders_lead_nowhere_else() {
    assert_fails("import os\nos.symlink('/etc/passwd', '/data/link')\nopen('/data/link').read()")
        .await;
    assert_fails("open('/data/../etc/passwd').read()").await;
    assert_fails("open('/tmp/../../etc/passwd').read()").await;
    assert_fails("open('/python-stdlib/../../etc/passwd').read()").await;
    assert_fails("import os\nos.rename('/python-stdlib/os.py', '/data/os.py')").await;
}
