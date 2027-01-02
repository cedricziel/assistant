//! [`CodeSandbox`] on the eryx engine.

use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};
use assistant_core::nested_tools::NestedToolCaller;
use assistant_core::types::sandbox::SandboxConfig;
use assistant_core::{
    CodeLanguage, CodeLimit, CodeOutcome, CodeRequest, CodeSandbox, CodeStatus, ScriptResult,
};
use async_trait::async_trait;
use eryx::{
    CancellationToken, ErrorKind, PrecompiledArtifact, RuntimeLibrary, Sandbox, SandboxBuilder,
    SharedEngineConfig, configure_shared_engine, language, state,
};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use crate::drive::drive;
use crate::files::Library;
use crate::network::{self, NetworkEnvironment};
use crate::slots::RunSlots;
use crate::tools::{self, Bridge};
use crate::{RuntimeFiles, embedded_runtime, embedded_shell, extract_runtime, shell};

/// File descriptors are shared with the whole server.
const MAX_OPEN_HOST_FILES: usize = 32;
/// Parsing takes many times the size of the text, on an async thread.
const MAX_RESULT_BYTES: usize = 1_000_000;
/// More than the engine lets a script have open, so there is always room for a
/// tool call. A smaller queue holds no less: the calls then wait inside the
/// engine, where they cannot be counted or refused.
const CALL_QUEUE: usize = 1 << 20;
/// A script waits for each network request but a close.
const NETWORK_QUEUE: usize = 32;

/// Runs Python or a shell script in a WebAssembly guest with no host
/// environment and no host files, and no network but the hosts its run lists.
/// The library Python imports from is a read-only copy in memory. A run can
/// write only to `/data` and `/tmp`, which are in memory and empty at the start
/// of every run.
pub struct EryxSandbox {
    /// Every run starts its own interpreter from this.
    sandbox: Sandbox,
    /// `None` when the build embeds no shell, or it does not load.
    shell: Option<Sandbox>,
    library: Library,
    slots: RunSlots,
    network: NetworkEnvironment,
}

impl EryxSandbox {
    /// Extract the runtime and the shell this build embeds into `install_root`
    /// and load them. `Ok(None)` when the build embeds no runtime. A shell that
    /// is missing or does not load is logged, and only Python runs. Blocks.
    ///
    /// `config` caps the runs of this value, so a process loads only one.
    pub fn load(install_root: &Path, config: &SandboxConfig) -> Result<Option<Self>> {
        let Some(archive) = embedded_runtime() else {
            return Ok(None);
        };
        load_runtime(archive, embedded_shell(), install_root, config).map(Some)
    }

    /// Everything the host decides for a guest. `guest` names only its code.
    pub(crate) fn start(
        guest: impl FnOnce(SandboxBuilder) -> Result<SandboxBuilder<language::Python, state::Has>>,
        files: &RuntimeFiles,
        config: &SandboxConfig,
    ) -> Result<Self> {
        configure_engine()?;
        let sandbox = guest(Sandbox::builder())?
            // The engine insists on host folders here. They stay empty, and
            // each run mounts the library over them.
            .with_python_stdlib(&files.empty)
            .with_site_packages(&files.empty)
            .with_library(RuntimeLibrary::new().with_preamble(preamble()))
            .build()
            .context("starting the sandbox")?;
        let library = Library::load(&files.stdlib, &files.site_packages)
            .context("reading the sandbox's Python library")?;
        Ok(Self {
            sandbox,
            shell: None,
            library,
            slots: RunSlots::new(config),
            network: NetworkEnvironment::default(),
        })
    }

    /// Run shell requests with the guest of `shell`.
    #[cfg(test)]
    pub(crate) fn with_shell_of(mut self, shell: EryxSandbox) -> Self {
        self.shell = Some(shell.sandbox);
        self
    }

    /// Resolve names and trust certificates as `environment` says, instead of
    /// as the system does.
    pub fn with_network_environment(mut self, environment: NetworkEnvironment) -> Self {
        self.network = environment;
        self
    }
}

/// Make a run free its memory before it gives its slot to the next one. With a
/// warm instance, the engine frees finished runs on a background thread. It also
/// keeps up to 64 MiB of each mapped for reuse, unless told to keep none.
fn configure_engine() -> Result<()> {
    // The engine is shared by the process and takes its settings once.
    static CONFIGURED: OnceLock<Result<(), String>> = OnceLock::new();
    CONFIGURED
        .get_or_init(|| {
            let config = SharedEngineConfig::default()
                .with_warm_instances(0)
                .with_pool_keep_resident_mb(0);
            configure_shared_engine(config).map_err(|error| error.to_string())
        })
        .clone()
        .map_err(anyhow::Error::msg)
        .context("configuring the sandbox engine")
}

/// The only place native code is loaded from disk.
fn load_runtime(
    archive: &[u8],
    shell_archive: Option<&[u8]>,
    install_root: &Path,
    config: &SandboxConfig,
) -> Result<EryxSandbox> {
    let files = extract_runtime(archive, install_root)?;
    let runtime = File::open(&files.runtime).context("opening the sandbox runtime")?;
    let length = runtime.metadata()?.len();
    let guest = |builder: SandboxBuilder| {
        // SAFETY: `extract_runtime` has just compared the file with the runtime
        // built into this binary, in a folder only this user can write.
        let artifact = unsafe { PrecompiledArtifact::from_file(runtime, length) }
            .context("loading the sandbox runtime; rebuild it with `make sandbox-runtime`")?;
        // SAFETY: as above.
        Ok(unsafe { builder.with_precompiled_artifact(artifact) })
    };
    let mut sandbox = EryxSandbox::start(guest, &files, config)?;
    let shell = shell_archive
        .context("this build embeds no shell")
        .and_then(|archive| shell::load(archive, install_root));
    match shell {
        Ok(shell) => sandbox.shell = Some(shell),
        Err(error) => warn!("run-shell is not offered: {error:#}"),
    }
    Ok(sandbox)
}

/// What runs before every script.
fn preamble() -> String {
    // The pre-initialised runtime carries the seed of `random` with it.
    format!(
        "import random as _r; _r.seed(); del _r\n{}",
        tools::PREAMBLE
    )
}

#[async_trait]
impl CodeSandbox for EryxSandbox {
    fn supports(&self, language: CodeLanguage) -> bool {
        match language {
            CodeLanguage::Python => true,
            CodeLanguage::Shell => self.shell.is_some(),
        }
    }

    async fn run(
        &self,
        request: CodeRequest,
        tools: Option<Arc<dyn NestedToolCaller>>,
    ) -> Result<CodeOutcome> {
        // Held until the run ends or is dropped. Time in the queue is not
        // active time.
        let Some(mut slot) = self.slots.take().await else {
            return Ok(without_output(CodeStatus::Busy));
        };
        let limits = &request.limits;
        let (scratch, library) = self.library.for_run();
        let (sandbox, volumes, tools, hosts) = match request.language {
            CodeLanguage::Python => (&self.sandbox, library, tools, Some(&request.network)),
            // A shell script gets neither tools nor a network.
            CodeLanguage::Shell => {
                let shell = self.shell.as_ref().context("this sandbox has no shell")?;
                (shell, Vec::new(), None, None)
            }
        };
        let executor = sandbox.executor();
        // Set when the guest, or a command it starts, is refused memory.
        let refused = Arc::new(AtomicBool::new(false));
        // The engine's clocks also count time spent waiting on the host, so
        // they are left off and the time is kept here.
        let mut execution = executor
            .execute(request.code.as_str())
            .with_preamble(sandbox.preamble())
            .with_memory_limit(limits.max_memory_bytes)
            .with_max_child_memory_bytes(Some(limits.max_command_memory_bytes))
            .with_memory_refusals(refused.clone())
            .with_fuel_limit(limits.max_instructions)
            .with_max_open_host_files(Some(MAX_OPEN_HOST_FILES))
            .with_vfs_storage(scratch)
            .with_volumes(volumes)
            // A token that nothing cancels, for what comes with it: the guest
            // then yields every 10 ms. Counting instructions alone lets bulk
            // copies, which cost few, hold up other tasks and the run's calls.
            .with_cancellation(CancellationToken::new());
        // Only a run with tools gets a channel for calls. Without one the
        // engine refuses every call at once and keeps nothing of it.
        let mut bridge = None;
        if let Some(offered) = Bridge::new(tools, limits.max_tool_requests) {
            let (calls, requests) = mpsc::channel(CALL_QUEUE);
            execution = execution.with_callbacks(&[], calls);
            bridge = Some((offered, requests));
        }
        // Without a listed host the engine refuses the network itself.
        let mut network = None;
        if let Some(hosts) = hosts.filter(|network| !network.hosts.is_empty()) {
            let (sender, requests) = mpsc::channel(NETWORK_QUEUE);
            execution = execution.with_network(sender);
            network = Some(
                network::serve(hosts.clone(), &self.network, requests)
                    .context("setting up the sandbox's network")?,
            );
        }
        // Not held to a turn's share of the thread, which Tokio counts in
        // operations. Past it a send waits although the queue has room, so the
        // call stays in the engine, unseen. The guest still yields every 10 ms.
        let execution = tokio::task::unconstrained(execution.run());
        // The guest and its calls run inside this future, so giving up on it
        // stops them.
        let done = match drive(execution, bridge, network, &mut slot, limits).await {
            Ok(done) => done,
            Err(limit) => return Ok(without_output(CodeStatus::LimitExceeded(limit))),
        };
        // A command refused memory can leave its part of a pipeline undone and
        // the script still successful. Python sees its own refusals.
        let cut_short = request.language == CodeLanguage::Shell && refused.load(Ordering::Relaxed);
        match done {
            Ok(done) => Ok(CodeOutcome {
                status: if cut_short {
                    CodeStatus::LimitExceeded(CodeLimit::Memory)
                } else {
                    CodeStatus::Completed
                },
                stdout: done.stdout_text(),
                stderr: done.stderr_text(),
                result: script_result(done.result, done.result_error),
            }),
            Err(error) => {
                // The peak includes a request the engine refused. Python turns
                // a refusal into many different failures. A shell's peak also
                // holds its commands' memory, which has a limit of its own.
                let out_of_memory = match request.language {
                    CodeLanguage::Python => error.stats().is_some_and(|stats| {
                        stats.peak_memory_bytes > Some(limits.max_memory_bytes)
                    }),
                    CodeLanguage::Shell => cut_short,
                };
                match error.into_kind() {
                    ErrorKind::ScriptFailed {
                        message,
                        stdout,
                        stderr,
                        exit_code,
                        ..
                    } => {
                        // Only a shell has an exit status. A Python failure is
                        // its traceback, at the end of `message`.
                        let (status, stderr) = match exit_code {
                            _ if out_of_memory => {
                                let written = match exit_code {
                                    Some(_) => String::from_utf8_lossy(&stderr).into_owned(),
                                    None => message,
                                };
                                (CodeStatus::LimitExceeded(CodeLimit::Memory), written)
                            }
                            Some(code) => (
                                CodeStatus::Exited { code },
                                String::from_utf8_lossy(&stderr).into_owned(),
                            ),
                            None => {
                                let (stderr, traceback) = split_traceback(message);
                                (CodeStatus::Failed { traceback }, stderr)
                            }
                        };
                        Ok(CodeOutcome {
                            status,
                            stdout: String::from_utf8_lossy(&stdout).into_owned(),
                            stderr,
                            result: ScriptResult::Unset,
                        })
                    }
                    ErrorKind::FuelExhausted { .. } => Ok(without_output(
                        CodeStatus::LimitExceeded(CodeLimit::Instructions),
                    )),
                    _ if out_of_memory => {
                        Ok(without_output(CodeStatus::LimitExceeded(CodeLimit::Memory)))
                    }
                    // A limit below what the interpreter starts with refuses
                    // it before there are statistics to read.
                    failure if failure.to_string().contains("exceeds memory limits") => {
                        Ok(without_output(CodeStatus::LimitExceeded(CodeLimit::Memory)))
                    }
                    // The interpreter itself went down, which a script can
                    // bring about. The engine keeps no output for it.
                    ErrorKind::Execution(details) => {
                        if brought_about_by_script(&details) {
                            debug!(%details, "a script stopped its interpreter");
                        } else {
                            warn!(%details, "the sandbox engine stopped a run");
                        }
                        Ok(without_traceback())
                    }
                    failure => Err(failure).context("the sandbox failed"),
                }
            }
        }
    }
}

/// Whether a script did this to itself, rather than the engine failing. The
/// engine reports both as the same kind of error.
fn brought_about_by_script(details: &str) -> bool {
    [
        "wasm trap:",
        "Exited with i32 exit status",
        "code contains NUL bytes",
    ]
    .iter()
    .any(|sign| details.contains(sign))
}

fn without_traceback() -> CodeOutcome {
    without_output(CodeStatus::Failed {
        traceback: "The interpreter stopped without a traceback: the script exited, \
                    aborted or crashed it. Its output is lost."
            .to_string(),
    })
}

/// A run that never started, or that the engine gave up on.
fn without_output(status: CodeStatus) -> CodeOutcome {
    CodeOutcome {
        status,
        ..CodeOutcome::default()
    }
}

/// The engine reports a failure as everything the script wrote to stderr with
/// the traceback at its end. Returns the two separately.
fn split_traceback(mut message: String) -> (String, String) {
    let start = message
        .find("Traceback (most recent call last):")
        .unwrap_or(0);
    let traceback = message.split_off(start);
    (message, traceback)
}

/// The guest serialises `result` itself and says why when it cannot.
fn script_result(json: Option<String>, error: Option<String>) -> ScriptResult {
    match (json, error) {
        (_, Some(error)) => ScriptResult::NotJson(error),
        (Some(json), None) if json.len() > MAX_RESULT_BYTES => ScriptResult::NotJson(format!(
            "result is too large: {} bytes of JSON, and the limit is {MAX_RESULT_BYTES}",
            json.len()
        )),
        // Python writes `NaN` and `Infinity`, which are not JSON.
        (Some(json), None) => match serde_json::from_str(&json) {
            Ok(value) => ScriptResult::Json(value),
            Err(error) => ScriptResult::NotJson(error.to_string()),
        },
        (None, None) => ScriptResult::Unset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_shell_that_does_not_load_leaves_python_working() {
        let Some(archive) = embedded_runtime() else {
            return;
        };
        let root = tempfile::tempdir().unwrap();

        let sandbox = load_runtime(
            archive,
            Some(b"not an archive"),
            root.path(),
            &SandboxConfig::default(),
        )
        .unwrap();

        assert!(!sandbox.supports(CodeLanguage::Shell));
        assert!(sandbox.supports(CodeLanguage::Python));
        let python = sandbox.run(CodeRequest::new("print(1)"), None).await;
        assert_eq!(python.unwrap().stdout, "1\n");
        let shell = sandbox.run(CodeRequest::shell("echo 1"), None).await;
        assert!(shell.is_err(), "{shell:?}");
    }

    #[test]
    fn only_a_trap_an_exit_or_unusable_code_is_the_scripts_doing() {
        for details in [
            "WASM execution error: error while executing at wasm backtrace:\n\nCaused by:\n    \
             wasm trap: call stack exhausted",
            "WASM execution error: error while executing at wasm backtrace:\n\nCaused by:\n    \
             Exited with i32 exit status 3",
            "code contains NUL bytes, which cannot be executed",
        ] {
            assert!(brought_about_by_script(details), "{details}");
        }
        for details in [
            "maximum concurrent limit of 1000 for stack memories reached",
            "WASM execution error: cannot allocate another handle: store handle limit exceeded",
            "execution task failed",
        ] {
            assert!(!brought_about_by_script(details), "{details}");
        }
    }
}
