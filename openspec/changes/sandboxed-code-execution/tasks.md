# Tasks

Ships as a stack of PRs, one per numbered group, each under about 500 changed lines and leaving `main` shippable. Every behaviour task starts with a failing test (`.claude/skills/tdd/SKILL.md`). Every group ends with `make lint && make format && make test` green.

Order:

```
1 (P0) → 2 → 3 (P1) → 4 → 5 (P2) ┬→ 6 (P3) → 7 (P4)
                                 ├→ 8 → 9 (P5)
                                 ├→ 10 (P6)
                                 └→ 6 and 10 → 11 (P7), 12 (P8)
```

Group 4 starts once group 3 is released. Groups 6, 8 and 10 can run in parallel. Group 7 needs only 6. Groups 11 and 12 both need 6 and 10.

## 1. P0: Track stable Rust

- [x] 1.1 Set `channel = "stable"` in `rust-toolchain.toml` and `rust-version = "1.100"` in `[workspace.package]`, inherited by every crate. Verify `cargo metadata` shows it for each crate and `make lint` passes on current stable.
- [x] 1.2 Replace `rustup show` with an update to current stable in `.github/actions/setup-rust` and the coverage, Docker, Flutter and release workflows. Verify CI logs print the current stable version in every job.
- [x] 1.3 Move the `rust:` builder images in `docker/` to the current release. Verify one image builds. The images were already on 1.101.0; no image build was run, because the implementing machine had no Docker.
- [x] 1.4 Update toolchain notes in the docs and Makefile comments that say the version is pinned. Verify with a search for `1.97` and "pin".

## 2. P1a: Runtime artifact and sandbox crate

- [x] 2.1 Add `scripts/build-sandbox-runtime.sh` and `make sandbox-runtime`: download the precompiler and `tzdata`, check committed checksums, build a pre-initialised baseline-CPU runtime. Verify it produces a runtime, and that a changed checksum fails before the tool runs.
- [x] 2.2 Define `CodeSandbox`, its request, outcome and limit types in `assistant-core`, and a scripted fake in `assistant-test-support`. Verify with unit tests on the fake.
- [x] 2.3 Create `crates/sandbox` with `eryx` pinned exactly and a `build.rs` that embeds the artifact when present. Verify builds with and without the artifact, and that `ASSISTANT_REQUIRE_SANDBOX=1` without it fails.
- [x] 2.4 Extract the runtime and standard library to the install root's `cache/sandbox/`. Verify tests for first use, reuse, a tampered file being replaced, mode `0700`, and two processes extracting at once.
- [x] 2.5 Run code and return output, `result` and tracebacks. Verify tests for success, exception after output, non-JSON `result`, state not surviving, and `Europe/Berlin`.
- [x] 2.6 Prove isolation. Verify tests that file, network (against a local listener that must see no connection), environment and subprocess access all fail.
- [x] 2.7 Enforce instruction, memory and active-time limits, the process-wide caps on running and unfinished runs, and the queue timeout. Verify a test per limit, and that another task progresses during an endless loop.
- [x] 2.8 Stop a run when its future is dropped. Verify the slot is free within one second and the guest has stopped using CPU.
- [x] 2.9 Write `docs/adr/adr-0029-sandboxed-code-execution.md` with the engine choice, the limits model, the macOS exceptions and the measured size and build-time change. Run `cargo deny check` and resolve new findings.

## 3. P1b: `run-code` tool and releases

- [x] 3.1 Add the `code_*` keys to `[permissions.limits]` and `[sandbox]` to `server.toml`, with range checks. Verify tests for defaults, overrides and a rejected `0`.
- [x] 3.2 Add `RunCodeHandler` in `crates/runtime`, registered by `register_run_code` only when given a sandbox. Verify tests with the fake for results, errors, capped output, a missing parameter, and absence without one.
- [x] 3.3 Add the built-in `run-code` allow rule. Verify tests that a scheduled turn runs it and that configured deny and ask rules win.
- [x] 3.4 Share one sandbox across all space runtimes and pass it to `register_run_code` for each. When the runtime is missing, log one warning; when it does not load, log one error with the reason. Verify tests that two spaces draw on the same slot cap, that a missing runtime warns once and that a broken one errors once.
- [x] 3.5 Add a hidden `assistant sandbox check` command that runs one script and sets its exit code. Verify it on a build with and without the runtime.
- [x] 3.6 Add a reusable workflow that builds the runtime on native x86-64 Linux, arm64 Linux and arm64 macOS runners, and feed it to the release, Docker and macOS jobs with `ASSISTANT_REQUIRE_SANDBOX=1`. Verify each target's binary passes `assistant sandbox check`, running arm64 musl on an arm64 runner. Confirm x86-64 musl here, since the spike did not cover it.
- [ ] 3.7 Sign the embedded macOS server binary with its own entitlements file (D8) and run `assistant sandbox check` on it before notarization. Verify the app itself has no new entitlements and notarization succeeds. CI cannot prove the entitlements: GitHub's macOS runners have System Integrity Protection disabled and do not enforce the hardened runtime, so neither `server-binary-check.yml` nor the release's check before notarization would notice a missing one. Run both binaries of the `macos-server-signed-adhoc` artifact on a Mac with it enabled.
- [x] 3.8 Delete `skills/hello-wasm`. Verify no reference remains and the skill tests pass.
- [x] 3.9 Write `docs/code-execution.md` and update `docs/tool-permissions.md` and `docs/operations/configuration.md`. Verify every documented example runs as written.
- [x] 3.10 Extend the `verify` skill with a `run-code` turn and run it. Confirm a web turn and a scheduled turn both return a computed value.
- [x] 3.11 Before releasing `run-code`, move the library and the runtime's precompiler to Wasmtime 51.0.2 or later, rebuild the runtime and remove the `wasmtime` ignores from `deny.toml`. `eryx` 0.17.1 needs the patch in `third_party/eryx` for this (D1). Verify `cargo deny check` passes without them.
- [ ] 3.12 Cap the runs of each organization, so that one cannot use up the slots all of them share (D3). Verify a test in which one organization is at its cap and another still gets a slot.
- [ ] 3.13 Once an `eryx` release accepts Wasmtime 51.0.2 or later, move to it and delete the patch, following `third_party/eryx/README.md`. Does not block a release. Verify `crates/sandbox` tests pass and `cargo tree -i wasmtime` shows 51.0.2 or later.

## 4. P2a: Nested tool calls behind the permission pipeline

- [x] 4.1 Add `ToolHandler::callable_from_code()`, default `false`, and opt in the tools in D5. Verify a test that lists exactly the callable built-ins, so adding one is a deliberate change.
- [x] 4.2 Define `NestedToolCaller` in `assistant-core` and expose its tools under `tools.` in `crates/sandbox`. Pass the engine a callback channel only when tools are offered, and limit the calls a script has open and the size of their names and arguments (D3). Verify tests for name mapping, collisions, parallel calls, tool errors, the distinct denial exception, the call limit and the host memory that unanswered calls hold.
- [x] 4.3 Implement the caller over `authorize_tool_call` and carry it in `ToolCallScope` from `dispatch_global_tool`. Verify tests that a deny rule stops a nested call, `allowed_tools` is respected, and an undecided call on an unattended turn is denied.
- [x] 4.4 Set the scope in the Subagent Process loop. Verify tests that nested calls are evaluated there, and that a direct MCP server call gets no tools.
- [x] 4.5 Record nested calls: audit event, metrics, child span, and name, status and duration in the result data. Verify no arguments or results appear in that data and that it stays under the 32 KB data cap.
- [x] 4.6 Forward nested attachments to the turn. Verify a test with a nested tool that returns an image.

## 5. P2b: Approvals and release

- [x] 5.1 Pause the active-time clock and release the running slot during an approval, and ask one at a time. Verify tests with a fake clock for an answer slower than the limit, a new run starting while every slot waits, two parallel undecided calls, reject and expiry.
- [x] 5.2 Cancel a pending nested approval when the turn is stopped. Verify the interaction resolves as `cancelled` and no tool runs.
- [x] 5.3 Confirm the web client shows a nested approval under the `run-code` row, and several in sequence. Verify with a widget test, and change the client only if it fails.
- [x] 5.4 List the callable Python names in the tool description for the current turn. Verify a test that it matches the turn's allowed tools.
- [x] 5.5 Document tools in code, denials and approvals in `docs/code-execution.md` and `docs/tool-permissions.md`. Verify the examples run as written.
- [x] 5.6 Extend the `verify` skill with a script that combines two MCP tool calls and one that asks for approval. Run it and confirm the unprinted results are absent from the stored conversation.

## 6. P3: Workspace files

- [ ] 6.1 Prove the engine behaviour: a read-only input mount, a writable output mount, and no access outside them through `..`, absolute paths or symlinks. Verify with tests in `crates/sandbox` that stay as regression tests.
- [ ] 6.2 Add `files` to `run-code`: expand with the file tools' confinement and evaluate each match as `file-read`. Verify tests for a denied path, `..`, a symlink escape, an entry with no match, and that the code never starts when one file is refused.
- [ ] 6.3 Stage allowed files under `cache/sandbox/runs/` and mount them. Verify tests that originals never change, unnamed files are invisible, and copies are removed after success, failure, cancellation and a simulated crash.
- [ ] 6.4 Save `/output` after a successful run, evaluating each file as `file-write`. Verify tests for a partial denial, a symlinked destination, a failed run saving nothing, and the result's file list.
- [ ] 6.5 Add and enforce the file count and size limits. Verify a test that a script writing without end stops within the output limit.
- [ ] 6.6 Document files in `docs/code-execution.md` and the new limits in `docs/operations/configuration.md`. Extend the `verify` skill with a CSV summary and run it.

## 7. P4: `run-shell`

- [x] 7.1 Prove the engine behaviour from Rust: pipelines over a mounted file, no host files or programs, a tool call as a command, and the instruction limit covering commands. Verify with tests in `crates/sandbox` that stay as regression tests.
- [x] 7.2 Extend `make sandbox-runtime` to fetch the shell, coreutils, `awk`, `sed`, `find`, `diff` and `jq` by committed digest and precompile them. Embed their licence texts and the Python runtime's, printed by `assistant sandbox notices`. Verify that a changed digest fails, and record the size in the ADR.
- [ ] 7.3 Embed and extract the shell files as in 2.3 and 2.4. Verify that a build with only the Python runtime offers `run-code` and not `run-shell`, and that `ASSISTANT_REQUIRE_SANDBOX=1` needs both.
- [ ] 7.4 Add a language to `CodeSandbox` requests and return exit code, stdout and stderr. Verify tests for success, a non-zero exit, exit 127, clean state between calls and cancellation.
- [ ] 7.5 Enforce the limits for commands and add `shell_max_command_memory_mb`. Verify tests for an endless loop, a full `/tmp`, and a command that runs out of memory mid-pipeline while the shell exits 0.
- [ ] 7.6 Add `RunShellHandler` with `command`, `files` and `/output`, its description and the built-in allow rule. Verify tests that a scheduled turn runs it, a deny rule stops it, rules for `bash` do not affect it, and a non-zero exit saves no output.
- [ ] 7.7 Expose callable tools as `tools.<name>` commands through the nested caller. Verify tests for flags, `--json`, a tool error, a denial, an approval and the call limit, and that no command reaches `run-code` or `run-shell`.
- [ ] 7.8 Run a pipeline in `assistant sandbox check`. Verify it passes in the release, Docker and macOS jobs on every target.
- [ ] 7.9 Document `run-shell`, its commands and when to use `bash` in `docs/code-execution.md`, `docs/tool-permissions.md` and `docs/operations/configuration.md`. Extend the `verify` skill with a scheduled turn that runs a pipeline over a workspace file and run it.

## 8. P5a: Workflow code step, server

- [x] 8.1 Pass completed steps' outputs to action executors. Verify tests for order, a node visited twice, and that existing action types behave as before.
- [x] 8.2 Accept and validate `code` nodes in `crates/storage`, with `success` and `failure` edges. Verify tests for empty code and edge validation.
- [x] 8.3 Add `CodeActionExecutor` with `trigger`, `steps` and `result`, and register it in `space_tasks.rs`. Verify tests for success, exception, a limit, oversized output and a missing runtime.
- [ ] 8.4 Build its nested caller from the space's system identity. Verify tests that a user's saved allow rule does not apply and an organization rule does.
- [x] 8.5 Document the step in `docs/code-execution.md` with an HTTP, code and assistant turn example. Verify the example runs as written. Run `make dump-openapi` and confirm no route changed.
- [x] 8.6 Stop code steps when the organization's permission rules do not allow `run-code`. Verify tests for `deny` by name, glob and argument pattern, an `ask` rule, and a rule for another tool.

## 9. P5b: Workflow code step, app

- [x] 9.1 Add the code step to the editor model and palette. Verify unit and widget tests, on desktop and mobile layouts.
- [x] 9.2 Extract a code config form widget with a monospace multi-line field. Verify widget tests for editing, saving and the empty state.
- [x] 9.3 Update the workflow editor Playwright baselines and describe the visual change in the PR. Verify `make lint-flutter && make test-flutter` and the e2e suite pass. No baseline changed: no test renders the palette or the config sheet, and the workflow screenshots pass unchanged. 13 e2e tests on chat, search and integrations screens failed on the implementing machine with and without the change.

## 10. P6: Network and secrets

- [x] 10.1 Prove the engine behaviour with a local TLS server: `urllib` over HTTPS, an unlisted host, a name resolving to a private address, and secret substitution. Record any Python HTTP client that does not work. Verify with tests that stay as regression tests.
- [x] 10.2 Parse and validate `[sandbox.network]` in `org.toml`. Verify tests for `*`, a malformed pattern, an unknown key, and a missing secret whose error shows no value.
- [ ] 10.3 Apply hosts, ports, methods, paths and `private` per organization, with the additions of D13. Parse `https_ports` and `http_ports`, and refuse `private` on a `*.` pattern. Verify tests that a refused request never reaches the server, that plain HTTP does not leave on an HTTPS port, that `private` does not open link-local or metadata addresses, and that one organization's hosts are closed to another.
- [ ] 10.4 Substitute and mask secrets. Verify tests for the right host, another listed host, plain HTTP, and masking in output, `result`, output files, logs and spans.
- [ ] 10.5 Add audit events and list hosts and secret names in the tool description. Verify tests that neither contains paths, headers or values.
- [ ] 10.6 Apply the same hosts to `run-shell` and ship `curl` as a command when at least one host is listed. Verify tests for a listed and an unlisted host, a secret placeholder, and that commands other than `curl` get no network.
- [ ] 10.7 Document network access, its risks and the difference from `web-fetch` rules in `docs/code-execution.md`, `docs/tool-permissions.md` and `org.toml`. Verify the example config loads.
- [ ] 10.8 Run `/security-review` on the group's diff. Verify every finding is fixed or answered in the PR.

## 11. P7: Resume

- [x] 11.1 Add the `sandbox_run_calls` table and its `SqliteStore` and `InMemoryStore` pair. Verify contract tests, deletion with the conversation and the 24-hour sweep.
- [ ] 11.2 Record completed nested calls as they finish, within the size limit. Verify tests that failed and denied calls are not recorded and that a crash keeps finished ones.
- [ ] 11.3 Replay on `resume_from`. Verify tests for matching, repeated identical calls, a changed argument, read-only results dropped after a live call, and a state-changing call never running twice.
- [ ] 11.4 Restrict resume to the same conversation, Persona and user, and refuse runs that used the network directly. Verify each refusal gives the specified error.
- [ ] 11.5 Return the run id on failure and mark replayed calls in the result data. Document resume in `docs/code-execution.md`. Extend the `verify` skill with a fail, fix and resume turn and run it.

## 12. P8: Skill scripts

- [ ] 12.1 Add `run-skill-script` with staged skill files, `sys.argv` and imports from `scripts/`. Verify tests for arguments, a reference file, path traversal, a non-Python script, an unknown skill and a Persona without access.
- [ ] 12.2 Add its rule subject `<skill>/<script>`, the built-in allow rule and the remote-skill ask rule. Verify tests that a local script runs on a scheduled turn, a deny pattern matches, and an allow rule cannot override the ask rule.
- [ ] 12.3 Narrow callable tools by `allowed-tools`, and give remote skills no tools and no network. Verify tests for each.
- [ ] 12.4 Check remote skill files against their manifest before each run. Verify a test that a changed cached file does not run.
- [ ] 12.5 Support `files` and `/output`. Verify a test that converts a workspace file.
- [ ] 12.6 Document it in `docs/code-execution.md` and `docs/mcp.md`, and update the `agentskills-spec` skill's `scripts/` section. Add one built-in skill script or a documented example, and verify it runs in the `verify` skill.
- [ ] 12.7 Run `/security-review` on the group's diff. Verify every finding is fixed or answered in the PR.
