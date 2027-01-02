//! What `run-shell` relies on the engine to do, shown on the shell and commands
//! this build embeds. An engine update has to keep all of it.

use std::future::Future;
use std::io::Write;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use assistant_sandbox::{embedded_shell, extract_shell};
use eryx::vfs::{ArcStorage, InMemoryStorage, VfsStorage};
use eryx::{
    Callback, CallbackError, CallbackHostResult, CallbackRequest, Command, ErrorKind, Executor,
    Sandbox, Schema, VolumeMount,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;

const COREUTILS: &[&str] = &[
    "cat",
    "head",
    "tail",
    "ls",
    "wc",
    "cp",
    "mv",
    "rm",
    "mkdir",
    "touch",
    "sort",
    "seq",
    "cut",
    "tr",
    "uniq",
    "basename",
    "dirname",
    "tee",
    "sleep",
    "paste",
    "comm",
    "date",
    "base64",
    "realpath",
    "readlink",
    "rmdir",
    "md5sum",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "b2sum",
    "printenv",
];

/// Each command file, and the names it answers to.
const COMMANDS: &[(&str, &[&str])] = &[
    ("coreutils", COREUTILS),
    ("awk", &["awk"]),
    ("sed", &["sed"]),
    ("find", &["find"]),
    ("diffutils", &["diff", "cmp"]),
    ("jq", &["jq"]),
];

const FUEL: u64 = 10_000_000_000;

/// `None` when this build embeds no shell. CI sets
/// `ASSISTANT_REQUIRE_SANDBOX=1`, so there the build fails instead.
fn shell() -> Option<Arc<Executor>> {
    static SHELL: LazyLock<Option<Arc<Executor>>> = LazyLock::new(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sandbox-install");
        let files = extract_shell(embedded_shell()?, &root).expect("the shell extracts");
        // SAFETY: `extract_shell` has just compared the files with the archive
        // built into this test.
        let builder = unsafe { Sandbox::builder().with_precompiled_file(files.shell) };
        let mut builder = builder.shell();
        for (file, names) in COMMANDS {
            let path = files.commands.join(format!("{file}.cwasm"));
            // SAFETY: as above.
            let mut command = unsafe { Command::from_precompiled_file(path) }.expect("it loads");
            // `find -exec` starts other commands.
            if *file == "find" {
                command = command.allow_spawn();
            }
            builder = builder.with_commands(names.iter().copied(), command);
        }
        Some(builder.build().expect("the shell starts").executor())
    });
    if SHELL.is_none() {
        // Written to the handle, which the test harness does not capture.
        let _ = writeln!(
            std::io::stderr(),
            "SKIPPED: no sandbox shell. Run `make sandbox-runtime` to run these tests."
        );
    }
    SHELL.clone()
}

/// A script that ran to its end.
#[derive(Debug)]
// `stderr` is for the message of a failed assertion.
#[allow(dead_code)]
struct Ran {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

/// A tool offered as a command, answered with its arguments.
struct Echo;

impl Callback for Echo {
    fn name(&self) -> &str {
        "tools.echo"
    }

    fn description(&self) -> &str {
        "Returns its arguments."
    }

    fn parameters_schema(&self) -> Schema {
        Schema::try_from_value(json!({
            "type": "object",
            "properties": {"text": {"type": "string"}},
        }))
        .unwrap()
    }

    fn invoke(
        &self,
        _: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, CallbackError>> + Send + '_>> {
        unreachable!("the host answers calls from its channel")
    }
}

async fn work_folder() -> VolumeMount {
    let files = InMemoryStorage::new();
    files.mkdir("/work").await.unwrap();
    files
        .write("/work/sales.csv", b"name,total\nb,20\na,3\nc,100\n")
        .await
        .unwrap();
    VolumeMount::read_only_storage("/work", Arc::new(files))
}

/// Run `script` with `/work` mounted. `calls` collects what it asks of the
/// host, which has no tools to offer without it.
async fn execute(
    shell: &Executor,
    script: &str,
    calls: Option<&mut Vec<(String, Value)>>,
) -> Result<Ran, ErrorKind> {
    let scratch = ArcStorage::new(Arc::new(InMemoryStorage::new()));
    let mut execution = shell
        .execute(script)
        .with_fuel_limit(FUEL)
        .with_vfs_storage(scratch)
        .with_volumes(vec![work_folder().await]);
    let (sender, mut requests) = mpsc::channel::<CallbackRequest>(16);
    if calls.is_some() {
        execution = execution.with_callbacks(&[Arc::new(Echo)], sender);
    } else {
        drop(sender);
    }
    let answer = async {
        let mut calls = calls;
        while let Some(request) = requests.recv().await {
            let arguments: Value = serde_json::from_str(&request.arguments_json).unwrap();
            if let Some(calls) = calls.as_deref_mut() {
                calls.push((request.name, arguments.clone()));
            }
            let _ = request
                .response_tx
                .send(CallbackHostResult::Ok(arguments.to_string()));
        }
        std::future::pending().await
    };
    let done = tokio::time::timeout(Duration::from_secs(120), async {
        tokio::select! {
            done = execution.run() => done,
            never = answer => never,
        }
    })
    .await
    .expect("the limits end every script");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match done {
        Ok(done) => Ok(Ran {
            exit_code: 0,
            stdout: text(&done.stdout),
            stderr: text(&done.stderr),
        }),
        Err(error) => match error.into_kind() {
            ErrorKind::ScriptFailed {
                exit_code: Some(exit_code),
                stdout,
                stderr,
                ..
            } => Ok(Ran {
                exit_code,
                stdout: text(&stdout),
                stderr: text(&stderr),
            }),
            other => Err(other),
        },
    }
}

async fn run(shell: &Executor, script: &str) -> Ran {
    execute(shell, script, None)
        .await
        .unwrap_or_else(|failure| panic!("{script}: {failure}"))
}

#[tokio::test]
async fn a_pipeline_reads_a_mounted_file() {
    let Some(shell) = shell() else { return };

    let ran = run(
        &shell,
        "cat /work/sales.csv | grep -v '^name' | awk -F, '{print $2}' | sort -n \
         | sed 's/^/total=/' | tee /tmp/totals; wc -l < /tmp/totals",
    )
    .await;

    assert_eq!(ran.exit_code, 0, "{ran:?}");
    assert_eq!(ran.stdout, "total=3\ntotal=20\ntotal=100\n3\n");
}

#[tokio::test]
async fn every_bundled_command_runs() {
    let Some(shell) = shell() else { return };

    let ran = run(
        &shell,
        &format!(
            "for command in {}; do $command --help >/dev/null 2>&1 || echo $command $?; done",
            COREUTILS.join(" ")
        ),
    )
    .await;
    assert_eq!((ran.exit_code, ran.stdout.as_str()), (0, ""), "{ran:?}");

    let ran = run(
        &shell,
        r#"awk 'BEGIN {print "awk"}'
echo sed | sed -n p
find /work -type f -name '*.csv' -exec wc -l {} \;
printf 'a\nb\n' > /tmp/old; printf 'a\nc\n' > /tmp/new
diff /tmp/old /tmp/new
cmp /tmp/old /tmp/old && echo same
echo '{"jq": [1, 2]}' | jq -c '.jq | add'
echo 'x y' | xargs -n1 echo item"#,
    )
    .await;

    assert_eq!(ran.exit_code, 0, "{ran:?}");
    assert_eq!(
        ran.stdout, "awk\nsed\n4 /work/sales.csv\n2c2\n< b\n---\n> c\nsame\n3\nitem x\nitem y\n",
        "{ran:?}"
    );
}

#[tokio::test]
async fn nothing_of_the_host_is_there() {
    let Some(shell) = shell() else { return };

    let ran = run(&shell, "cat /etc/passwd /proc/self/environ").await;
    assert_eq!((ran.exit_code, ran.stdout.as_str()), (1, ""), "{ran:?}");

    for program in ["python3", "curl", "git", "/bin/sh"] {
        let ran = run(&shell, &format!("{program} --version")).await;
        assert_eq!(ran.exit_code, 127, "{program}: {ran:?}");
    }

    let ran = run(&shell, "ls /; find / -name passwd").await;
    assert_eq!(ran.stdout, "data\ndev\ntmp\nwork\n", "{ran:?}");

    // Set by the shell and the engine, none taken from this process.
    let ran = run(&shell, "printenv | cut -d= -f1 | sort; printenv HOME PATH").await;
    assert_eq!(
        ran.stdout,
        "HOME\nLANG\nLC_ALL\nPATH\nPWD\nSHLVL\nTERM\nTMPDIR\nUSER\n_\n/tmp\n/eryx/bin\n",
        "{ran:?}"
    );
}

#[tokio::test]
async fn a_read_only_mount_cannot_be_changed() {
    let Some(shell) = shell() else { return };

    for script in [
        "echo x > /work/new",
        "echo x >> /work/sales.csv",
        "rm /work/sales.csv",
        "mv /work/sales.csv /tmp/gone",
        "sed -i s/a/z/ /work/sales.csv",
    ] {
        let ran = run(&shell, script).await;
        assert_ne!(ran.exit_code, 0, "{script}: {ran:?}");
    }
}

#[tokio::test]
async fn a_tool_is_a_command() {
    let Some(shell) = shell() else { return };
    let mut calls = Vec::new();

    let ran = execute(
        &shell,
        "tools.echo --text 'first call' | jq -r .text; \
         echo second | xargs tools.echo --text",
        Some(&mut calls),
    )
    .await
    .unwrap();

    assert_eq!(ran.exit_code, 0, "{ran:?}");
    assert_eq!(ran.stdout, "first call\n{\"text\":\"second\"}\n", "{ran:?}");
    assert_eq!(
        calls,
        [
            ("tools.echo".to_owned(), json!({"text": "first call"})),
            ("tools.echo".to_owned(), json!({"text": "second"})),
        ]
    );
    assert_eq!(run(&shell, "tools.echo").await.exit_code, 127);
}

#[tokio::test]
async fn the_instruction_limit_covers_the_shell_and_its_commands() {
    let Some(shell) = shell() else { return };

    for endless in [
        "while :; do :; done",
        "while :; do true | cat; done",
        "awk 'BEGIN { while (1) {} }'",
        // A command that runs out takes the script with it.
        "awk 'BEGIN { while (1) {} }' || true; echo survived",
        "seq 1 1000000000000 | wc -l",
        // Not `{}` in the program, which `find` replaces with the path.
        "find /work -type f -exec awk 'BEGIN { while (1) x = 1 }' {} \\;",
    ] {
        let ran = execute(&shell, endless, None).await;

        assert!(
            matches!(ran, Err(ErrorKind::FuelExhausted { .. })),
            "{endless}: {ran:?}"
        );
    }
}
