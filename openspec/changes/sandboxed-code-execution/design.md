# Design

## Context

See `proposal.md` for motivation. Constraints that shape the approach:

- `Orchestrator::authorize_tool_call` (`crates/runtime/src/orchestrator/dispatch.rs`) runs the permission pipeline. `ToolExecutor` is policy-free by decision (ADR-0023), so a tool that calls the executor itself bypasses every check.
- The same gate is called from two places: `dispatch_global_tool` and the Subagent Process loop in `subagent.rs`. The MCP server calls the policy on its own.
- `ToolCallScope` (`crates/runtime/src/interaction/ask_user.rs`) is a task-local that carries the event sink and call id to a running tool. It does not reach spawned tasks, and only `dispatch_global_tool` sets it.
- Files under the install root follow one layout. Library code may not look up the home directory (`tests/workspace_home_dir_lint.rs`).
- Release builds cover Linux glibc and musl on x86-64 and arm64, plus macOS arm64. The arm64 musl build and both Docker binaries are cross-compiled on an x86-64 runner.

### Spike results

Measured on 2027-01-01 with `eryx` 0.17.1 and Rust 1.101.0 on an Apple Silicon Mac, and on arm64 Alpine 3.25.0 under Docker. The spike code was thrown away.

| Question | Result |
| --- | --- |
| Does it run on musl? | Yes. A static arm64 musl binary passed the same checks on plain Alpine. x86-64 was not tested. |
| Cost of a run, runtime as `eryx-precompile setup` builds it | Median 155 ms (30 runs) |
| Cost of a run, pre-initialised runtime | Median 0.9 ms, maximum 3.8 ms (30 runs) |
| Host files, environment, network, subprocess | None reachable. The environment held only two Python path variables. |
| 300 MB allocation | `MemoryError` in the script. The host was unaffected. |
| 200 MB of output | The guest aborted at its memory limit. Host memory stayed flat. |
| Does waiting in a host callback count towards `execution_timeout`? | **Yes.** A 3 s wait failed a run with a 2 s timeout. |
| Does it count towards the fuel limit? | No. The same wait used 2 million of 1 billion instructions. |
| Fuel speed | 10 billion instructions of `while True: pass` took 1.5 s |
| Time zones | `zoneinfo` failed: no time zone data is included |
| Runtime size, pre-initialised | 41 MB, 14 MB compressed |
| Whole spike binary | About 71 MB, without LTO |
| Precompile for another CPU architecture | Refused: an arm64 host could not target x86-64 |
| macOS hardened runtime | Blocked unless two entitlements are set (D8) |
| `make lint` and format check on Rust 1.101 | Clean, no changes needed |

The shell was tested separately with Eryx 0.17.1's Python package in a Linux arm64 container. It has not been run from Rust, on macOS or on x86-64.

| Question | Result |
| --- | --- |
| Pipelines with `sort`, `cut`, `uniq`, `awk`, `sed`, `find`, `diff`, `jq` | Correct output, 1 to 6 ms each |
| Built-in `grep` with `-r`, `-n`, `-l`, `-i`, `-E`, `--include` | Works, so `rg` is not needed |
| Host files and environment | `/etc/passwd` is absent. The environment held only the sandbox's own variables. |
| Unknown command (`git`) | Exit code 127 |
| Write to a read-only mount | Refused |
| Tool call as a command, in a pipeline | Works |
| Endless loop, and a long `seq \| sort` | Both stopped by the instruction limit |
| 500 MB written to `/tmp` | `No space left on device`. The default cap is 64 MiB, held in host memory. |
| `sort` of 240 MB in the middle of a pipeline | `sort` failed, but **the pipeline still exited 0** |
| Size on macOS arm64: shell and coreutils | 27 MB, 11 MB compressed |
| Size on macOS arm64: `awk`, `sed`, `find`, `diff`, `jq` | 21 MB, 8 MB compressed |

P3 and P5 to P8 rest on Eryx 0.17.1's documentation. Every phase from P3 on starts by proving the engine behaviour it needs.

Facts from the code that shape P3 and P5 to P8:

- Rules match individual paths, for example `deny = ["file-read(<workspace>/private/**)"]`. The engine's folder mounts know nothing about them.
- A workflow action receives only its own config and the trigger payload (`WorkflowActionInput`). Earlier steps' outputs are stored but never passed on.
- Remote skill names contain `__` and local names cannot, so a rule can tell them apart.
- The engine refuses non-public addresses by default, including for hosts that are allowed by name.

## Goals / Non-Goals

**Goals:**

- One gate for direct and nested tool calls, with no second implementation of the policy.
- Engine details stay in one crate, so the engine can be replaced.
- Fail closed: a missing runtime, missing turn context or unknown tool removes capability and never adds it.

**Non-Goals:**

- Hiding side channels such as timing between runs in one process.
- Separate sandbox worker processes. Revisit if a sandbox escape is published for the engine, or if a run is shown to harm other turns.

## Decisions

### D1. Eryx, embedded, behind our own trait

New crate `crates/sandbox` (`assistant-sandbox`) owns the `eryx` dependency. `assistant-core` defines `CodeSandbox` (run code with limits and a tool caller, return an outcome) plus plain request and outcome types. No `eryx` type appears outside the crate. `assistant-test-support` gets a scripted fake.

Eryx gives real CPython, async host callbacks, fuel limits and a Rust API. It is pre-1.0 and mostly one maintainer's work, so the trait is the exit. Pin it exactly (`=0.17.1`): the runtime must be built by the same engine, so the pin and the runtime change together. Do not rely on Wasmtime to enforce this between patch releases: its version check compares only the major version. A 51.0.0 runtime happens to fail in 51.0.2, with a decoding error, because the recorded compiler settings changed shape. `crates/sandbox/tests/engine_version.rs` checks the version itself.

**Temporary patch.** `eryx` 0.17.1 pins `wasmtime-environ = "=51.0.0"`, which holds Wasmtime at a release with open advisories. Until upstream releases the fix, `[patch.crates-io]` points at `third_party/eryx`: the published crate with only the Wasmtime requirements raised to 51.0.2, and the files the library build never reads left out. `scripts/test_vendored_eryx.py` compares it with the checksummed crate. `third_party/eryx/README.md` says when and how to delete it. The cost is 2 MB of vendored source, and `cargo deny` not checking advisories for `eryx` itself while it is a path dependency.

Alternatives:

- **Containers.** Need a Docker daemon next to the server, which the single-binary and macOS app installs do not have.
- **OS sandboxes around `bash`.** Differ on each platform, and give no typed way to call tools.
- **Eryx's gRPC server.** Another service to run. Kept as the fallback if embedding fails on a target.
- **Eryx's MCP server.** Works today through `mcp` config with no code, but nested calls would skip our permission pipeline.

### D2. Ship a pre-initialised runtime, extracted to the install root

The runtime is built with `--preinit`, which takes a run from 155 ms to under 1 ms. The standard library and time zone data (`tzdata`, mounted as site-packages) are packed with it into one `runtime.tar.zst` per target triple.

Eryx only loads a precompiled runtime with its `preinit` or `embedded` feature, so the crate enables `preinit`.

Do not use Eryx's `embedded` feature. It extracts into the user's home cache folder, which breaks the install-root rule. `crates/sandbox` embeds the archive itself and extracts it to `<install root>/cache/sandbox/<hash of the archive>/` on first use, with folders `0700` and files `0600`. Before each process uses an extraction, it compares every file with the embedded archive and replaces a tree that differs, which takes about 0.5 s on x86-64. A file lock serialises processes. `cache/` is already left out of backups. Extractions of earlier versions stay until someone clears the cache, because an older server may still be reading one.

`build.rs` follows `crates/web-ui`: embed the artifact if it exists, otherwise build without it. `make sandbox-runtime` creates it. A missing artifact means `run-code` is not registered. Release builds set `ASSISTANT_REQUIRE_SANDBOX=1`, which makes a missing artifact a build error.

Loading a precompiled runtime is an `unsafe` call, because it executes the file as native code. It is confined to one function that extracts and compares first.

The standard library and time zone data are read into memory once per process, which takes about 30 ms and 26 MB, and every run shares that copy read-only. They are not mounted from disk, because open listings of a host folder are not bounded (D3). The engine insists on host folders for both, so it gets an empty one, which the in-memory copy covers.

### D3. Limits: fuel for CPU, our own clock for time

Eryx's `execution_timeout` counts time spent waiting for approval, which can be 10 minutes. So it and `callback_timeout` are turned off, and the crate enforces:

| Key in `[permissions.limits]` | Default | Meaning |
| --- | --- | --- |
| `code_max_instructions` | 50 billion | CPU work. About 7 s on the spike machine, by extrapolation. |
| `code_max_active_secs` | 120 | Wall-clock time, stopped while only a person can move the run on, and while it is queued |
| `code_max_memory_mb` | 128 | Python memory |
| `code_max_total_secs` | 1,800 (up to 86,400) | Wall-clock time from the moment the run has its first slot, waits included |
| `code_max_output_chars` | 50,000 | Characters sent to the LLM of each of stdout, stderr, the traceback and `result`. Keeps the tail, as `bash` does. |
| `code_max_tool_calls` | 100 | Nested calls per run. A run may also make no more than ten times as many requests, and at least 1,000 (D4). |

A run stopped at the instruction or active-time limit leaves no output, because the engine returns none. A refused allocation reaches the script as a Python error, so output is kept; the run reports the memory limit if it then fails.

Concurrency is a process-wide resource shared by all orgs, so it belongs in `server.toml`: `[sandbox] max_concurrent_runs = 4`, `max_unfinished_runs = 6`, `queue_timeout_secs = 30`.

Both caps are shared by all organizations, with nothing set aside for any of them. One organization can use them all, and the others then get a busy result until its runs end. Accepted for now: every run is bounded, and the caps protect the server first. Task 3.12 adds a cap per organization.

Loading rejects `0` for every key above and below, and `code_max_active_secs` over 3600, `code_max_memory_mb` over 4096 (the most a 32-bit guest can address), `code_max_total_secs` over 86,400, `queue_timeout_secs` over 3600, `max_concurrent_runs` over 512 (the engine holds 1,000 interpreters per process) and `max_unfinished_runs` over 1024.

A run that waits for approval gives up its running slot and takes one again before it continues. It stays in memory, which the unfinished cap bounds: the table below gives the worst case. An idle run in the spike peaked at 12 MB. This avoids suspending and re-running scripts only to free slots.

"Waits for approval" has to be read narrowly, or a script that holds one prompt open computes for free. The active-time clock stops, and the slot is given up, only while both are true:

- **The guest is idle.** Whenever the guest is polled, the time counts. The run drives the guest with its own waker, so it sees whether the guest asked to go on. The guest yields every 10 ms while it computes, bulk copies included, and Tokio can put the wake off. So idle is believed only once the thread has had a turn and the guest still has not asked.
- **Every call the host has let through waits for a person.** A tool that runs beside a pending approval is charged, and so is a script that sleeps with nothing to wait for.

A run whose guest wants to go on waits in line for a slot again, without a time limit of its own. That wait is not active time. Every holder of a slot has a running clock, so a slot always comes free: when every slot is taken, nothing deadlocks.

Waits alone would let 100 calls with 10 minutes each keep a run for 17 hours. `code_max_total_secs` bounds the whole run from the moment it has its first slot. At that point the run is stopped like at any limit: the script cannot catch it, its output is lost, the result names the setting, and an approval still open resolves as `cancelled`.

A run frees its memory before it gives up its slot, so the running cap bounds memory too. The engine's defaults do not do that: its pool of warm interpreters frees finished runs in the background, and it keeps up to 64 MiB of each mapped for reuse. Both are turned off for the whole process. `pass` then takes about 1.1 ms instead of 0.3 ms, and a script that fills 16 MB about 4.6 ms.

Freed heap memory also has to go back to the system. glibc keeps it in the arena of the thread that allocated it, and the next run often uses another arena: six waves of four runs that use every limit left 1.6 GB with the process. So on glibc, a run that held its slot for 50 ms or more calls `malloc_trim(0)` before the slot is free. The call blocks, so it runs on a short-lived thread of its own, and the caller has its answer already. It took 3 to 9 ms in the median and 38 ms at most, which delays only the next run in that slot. Shorter runs are not trimmed: 40 waves of four such runs stayed within 25 MB. Fewer arenas (`M_ARENA_MAX`) or another allocator would change the whole server for the sake of the sandbox. musl, which the Docker image uses, gives such memory back without help (measured with a stand-in program that allocates the same way). macOS is not measured, and nothing is trimmed there.

What scripts can make the server hold at the default settings, above the server's own memory (x86-64, glibc):

| | Memory | How the figure was got |
| --- | --- | --- |
| One run that fills every store | up to 590 MB | measured as resident memory, twice and independently: 540 and 590 MB |
| 2 such runs at once | 1.1 GB | measured |
| 6 such runs at once, which is as many as can be unfinished | 3.6 GB | one run, multiplied |

Each run filled the scratch folders, used up its listings, started timers until the engine had no handles left, let errors fill its result budget, left eight calls running with the arguments that parse into the most, and had the engine take the names of further calls until the script's memory was nearly full. This is the worst mix found, not a proof that none is worse.

`asyncio.sleep` starts a timer in the host that nothing counts. A script can start about 99,000 before the engine runs out of handles, which holds about 100 MB, with or without tools. Open files take the same handles, so a run cannot have the most of both. A run without tool calls holds up to 320 MB (measured): 128 MB of Python memory, up to 32 MB for the scratch folders, 64 MiB of folder listings and about 100 MB for timers and open files. Captured output competes with the rest for the script's memory, and output that is not UTF-8 grows to three times its size when the run ends.

A run counts as unfinished until it ends, so one that waits for an approval counts towards `max_unfinished_runs` and holds what it holds. Calls that wait add nothing to the figures above (reasoning, with one measurement): the calls let through hold no more parsed arguments than eight of the largest, waiting or not, and waiting calls with wide arguments grew the heap by 123 MB.

What an operator may raise, and what it costs:

| Setting | Cost | How the figure was got |
| --- | --- | --- |
| `max_unfinished_runs` | 600 MB for each run added | the highest one-run figure, rounded up |
| `max_concurrent_runs` | nothing more while it is at most `max_unfinished_runs` | reasoning: a run holds the same whether it executes or waits |
| `code_max_memory_mb` | about 2 MB per unfinished run for each MB | the slope between 256 and 512, one run each, measured before timers were counted; above 512 extrapolated |
| `code_max_tool_calls` | raises the request limit with it; a run still stays under 600 MB | measured with the request limit off: 583 MB |
| `code_max_instructions`, `code_max_active_secs`, `code_max_total_secs`, `code_max_output_chars`, `queue_timeout_secs` | nothing: none of them sizes a store | reasoning |

`code_max_tool_calls` has no maximum. P3 raises the scratch folders to 64 MiB, which adds 50 to 100 MB per run, so it has to revisit `max_unfinished_runs`. A shell run may add 192 MB for its commands (D16). After the last run, 40 to 90 MB stay with the process.

A run gets a channel for nested calls only when its caller offers tools. Without one the engine refuses every call at once and keeps nothing of it. With one, the engine keeps something of every call until the script collects the reply, and offers no limit of its own. The host bounds that three ways: it stops a run that makes more requests than it may, it limits what it accepts and what its replies add up to (D4), and it answers a call it refuses at once.

The count is only as good as the delivery. Tokio holds a task to 128 channel and timer operations a turn, and past that the engine's send waits although the queue has room, so the call stays inside the engine where nobody counts or answers it. The future that runs the script is therefore not held to that budget. The guest still gives up the thread every 10 ms, which a test checks, and the request limit takes effect when the host next looks, within such a slice. A script that floods the host grew the heap by under 20 MB before it was stopped, against nearly 300 MB for one that opens calls until the engine has no room. Names and arguments are bounded by the script's memory, because the limit does not make them smaller: 100 calls with names of 900,000 characters grew the heap by 94 MB at its peak. A shorter channel holds no less, because calls then wait inside the engine (measured with 64 places).

Every run has an in-memory `/data` and `/tmp` that together hold 16 MiB and 1,024 entries and are empty at the start of the next run. They come with the engine's `unstable-vfs` feature, which the crate needs because the engine limits open host files only with it. A run may hold 32 open: descriptors are shared with the whole server.

The engine's in-memory storage counts only what files hold, so `crates/sandbox/src/files.rs` wraps it for what it leaves out:

- **Shrinking a file** keeps its allocation. Once a file has shrunk by as much as is left of it, what is left is copied and the allocation freed. So files never hold more than twice what is counted, and cutting off a little copies nothing.
- **A path** is at most 256 bytes long. Every open file holds four copies of its path, and a script can open about 100,000, the engine's limit on handles.
- **Listings** may hold 64 MiB of entries in all, counted over the run's whole life, because nothing tells when one is closed. That is about 200 listings of a full scratch folder. A refused listing does not count, so smaller ones still work.

Beyond a limit the script gets an `OSError`.

The host gives a guest no network and no files of its own, whatever code the guest runs. Python is not what enforces this. A hand-written guest in `crates/sandbox/src/raw_guest` calls the host directly, and its tests pin the result: TCP and UDP sockets, name lookup (WASI 0.2 and 0.3) and the engine's own network interface are refused. The only folders are the two scratch folders and the Python library in memory, and no path leads out of them.

A `result` over 1 MB of JSON is not parsed, because parsing takes many times the size of the text. The pre-initialised runtime carries the seed of `random`, so each run reseeds it, at about 0.3 ms.

It carries the seed of Python's string hashes too, which cannot be changed after the interpreter has started. So strings hash the same in every run and on every install of a build. Input made to collide can therefore slow down a script that puts it in a `dict` or `set`. That costs the run its own CPU limit and nothing else. Scripts must not use `hash()` for anything secret.

When the interpreter goes down, the log has it at `debug` if the script trapped, exited or was not runnable, and at `warn` otherwise, because then the engine is at fault or out of a shared resource.

### D4. Nested calls go through a caller the turn supplies

```
LLM ──run-code──▶ authorize_tool_call ──▶ RunCodeHandler ──▶ CodeSandbox
                        ▲                                        │
                        │            await tools.web_fetch(...)  │
                        └──────────── NestedToolCaller ◀─────────┘
                                   authorize, execute, audit
```

`NestedToolCaller` is a trait in `assistant-core`: list the callable tools, and call one. The runtime implements it over the turn's `ExecutionContext`, tool overlay, event sink and task context. Its `call` runs the gate behind `authorize_tool_call`, which is owned so that a call needs no borrow of the orchestrator, then the executor, then metrics, the span and the audit record. The caller closes when the outer tool call ends or is dropped, or when its Subagent Process is terminated: calls in flight are dropped and later ones refused. A call the script cancels is dropped too: one still waiting for its turn never runs, and one already running stops where it is, which can leave a tool's work half done. It offers only what the turn offers its model, plus `web-search` and `web-fetch` where the provider hosts them: the hosted version replaces ours for the model, and a script cannot use it. It never offers `run-code` or `run-shell`, whatever they declare. A nested tool gets no caller of its own.

The caller keeps one record per call and the files the calls attach. `execute_in_scope` takes both when the outer call returns, and result finalization puts the record in the result data, cut to fit the data cap, and runs the skill log and `tool.result` webhooks for each call that ran. It delivers those webhooks eight at a time, in no set order, and waits 10 s at most; the rest are delivered in the background and are lost only if the process ends first. The record holds the first 16 KiB of each observation, and the caller at most 25 MB of files, as much as one upload; the outer result says how many did not fit. A turn that is dropped has no result to carry the record, so only the audit events and spans remain.

The caller travels in `ToolCallScope`, and the Subagent Process loop starts setting that scope too. `RunCodeHandler` lives in `crates/runtime` beside `AskUserTool` for this reason. It reads the scope once before the run and passes the caller to the sandbox, because task-locals do not survive a spawn.

No scope means no caller, which means no tools. That is how the direct MCP server path and any future caller stay safe by default. An MCP client that wants tools inside code can use `run-prompt`.

Alternative: give `ToolExecutor` the policy. Rejected in ADR-0023 for reasons that still hold.

`CodeSandbox::run` takes the caller beside the request. In the script, `tools` is a fixed piece of Python that sends each name and its arguments to the host, so nothing from a tool is ever turned into source. A failed call raises `ToolError` and a denied one `ToolDenied`; neither is a subclass of the other.

The crate answers the guest's requests itself (`eryx`'s `unstable-internals`), not with the engine's callback handler. That handler parses the arguments before anything can check their size, and goes on running calls after a run is dropped. Calls run inside the run's future, so they stop with it. Per run:

| Bound | Value |
| --- | --- |
| Requests | ten times `code_max_tool_calls`, and at least 1,000. Refused and cancelled ones count. One more stops the run, and its output is lost. Calls that started before then may have done part of their work. |
| Calls at work at once | 8. A call that waits for a person is not at work, so nine undecided calls all reach their prompt, and calls that need nobody are not held up. |
| Calls let through, waiting or not | Their parsed arguments hold no more than those of eight calls of the largest size. A smaller call passes a larger one that does not fit. |
| Tools running at once | 8, which the runtime enforces too: one "allow always" can settle many calls. |
| Arguments of one call | 1,000,000 bytes of JSON and 50,000 values, where a list or an object counts as 4 |
| Arguments of all unfinished calls | 32,000,000 bytes, counting 4,096 more for each call |
| One result | 4,000,000 bytes of JSON |
| All results, errors and denials | 64,000,000 bytes of JSON. After that a refusal is a short fixed text, which still says whether the tool ran, failed or was denied. |
| Error text | 50,000 characters, and 200 of an error from parsing arguments |

Calls parse their arguments one at a time and yield first, so that a run does not hold an async thread for many parses in a row.

Tool calls add to what a run holds on the host (D3). On x86-64, the attacks in `crates/sandbox/tests/tool_memory.rs`, each run on its own with the request limit off, grew the heap by at most 128 MB, except the one that opens calls until it cannot, which reached 294 MB. Unchecked, 1 MB of hostile arguments alone parses into 76 MB, and every unfinished call could hold as much.

### D5. Tools opt in

`ToolHandler::callable_from_code()` defaults to `false`. It returns `true` for:

- MCP tools
- `file-read`, `file-write`, `file-edit`, `file-search`
- `web-search`, `web-fetch`
- `bash`

`bash` still needs approval or a rule for every call. Left out: `run-code`, `run-shell`, `agent`, `ask-user`, `render-*`, `voice-response`, `image-generate`, `process`, `skill` (loading one changes turn state), `plan-update`, `memory` and `schedule` (one call can change stored data). A new tool is not callable until someone decides it should be.

The LLM already sees every tool's schema, so the `run-code` description only lists the Python names that are callable this turn: those the turn offers and allows, less those the rules refuse whatever the arguments. A turn that cannot ask also leaves out those that nothing could allow. Listing a name grants nothing, and the decision model is not asked. Only names go in, never a description that a tool supplies. Many MCP tools can be connected, so the description is cut at 1024 characters, which some providers require of a tool description. Built-in tools come first, and the text says how many names were left out.

### D6. `run-code` is allowed by default

It joins the built-in allow rules. Without tools the code can only use bounded CPU and memory. With tools, each call is judged on its own. Asking about `run-code` itself would train users to approve code they cannot assess, and would deny it on the unattended turns that need it most.

The remaining risk is speed, not new reach. Calls that are already allowed without asking, such as `file-read` and `web-search`, can now be chained faster. `code_max_tool_calls` bounds that, every nested call is audited, and `deny = ["run-code"]` turns it off.

### D7. Approvals in a run are serialised and keyed to the outer call

Nested approvals use the nested tool's name and arguments with the outer `tool_call_id`, so the card appears under the `run-code` row. An "allow always" answer saves a rule for the nested tool, as it does today.

A lock in the caller asks one at a time; calls that need no approval do not take it. A call that has waited for the lock reads the rules again before it prompts, so an "always" answer settles the calls queued behind it. The decision model is not asked twice.

A script can retry what was refused, and one reviewer got 99 prompts that way. It can also give a question up, with `asyncio.wait_for` around the call, and ask anew: a second reviewer got 100 prompts from 100 calls. So the turn remembers, for all its runs together:

- what the user rejected or let expire. The same tool with the same arguments is not asked about again, and after 3 refusals nothing undecided is. The count is small enough that a script cannot wear the user down and large enough that a user who rejects one command can still allow the next.
- whether a question was given up after it was put to the user. Then nothing undecided is asked any more, whether the script gave up the call or the run ended. The next question would also take the place of the one on screen, under the user's hand. A call given up while it still waits its turn was never shown and costs nothing.

The scope is the turn because the model can run a script again and would get the same questions anew. A turn's loop makes this state and every run of the turn shares it, together with the lock that puts one question at a time. The next turn starts without it. Calls the model makes itself are not counted or limited: each is written out in the conversation.

The state lives in memory with the running turn. A turn that the bus delivers again after a transient failure, up to 10 times, starts with none, so it can ask what was refused before.

The next question waits until the refusal before it is noted. A full event stream delays that, and no longer than the run lasts.

The prompt belongs to the call. When the call is given up, or the outer call ends or its turn is stopped, a pending interaction resolves as `cancelled` at once, so a later answer is refused and saves no rule, and the call stops counting as waiting. A terminal on Unix stops reading too.

A Unix terminal asks differently from a pipe. After it prints a question, for any call, it discards what arrives and waits until no whole line has come in for 700 ms, so neither an answer typed at an earlier question nor a paste still coming in counts. Withdrawing the question, or Ctrl-C, ends the wait at once. It then prints `Type yes to allow, no to refuse: ` on a new line. Only the word `yes` allows. An empty line or a bare `y` is no answer, and the marker is printed again. Anything else, and end of input, refuses, so a pasted text is settled by its first such line. Piped answers keep `Proceed? [y/N]`, take `y` or `yes`, and are not delayed or discarded. So do builds that are not Unix, for which no CLI is released.

This narrows what can answer by accident. It does not close it:

- A paste that stops for 700 ms or more and then sends a line `yes` allows. Blank lines and `y` lines before it are skipped.
- The terminal stays in line mode, where a half typed line cannot be seen. It is discarded with the rest but does not extend the wait, so a line being sent as the wait ends loses its head, and what follows counts as a line of its own.
- An answer typed after the marker counts for the question on screen, whichever one the person meant.

The wait also grows with what was pasted: a terminal holds about 4 KB of it at a time, so each 700 ms clears no more, and 200 KB delays the marker by about half a minute.

Where a terminal cannot stop reading, which is everywhere but Unix, the answer to a withdrawn question is ignored and the script gets no second question over it. A call the model makes itself does not wait for the lock that holds the script back, so its question can go up over the old one, and the person must answer twice.

`NestedToolCaller::approval_waits` is a watch on the number of calls waiting for a person, queued ones included. The run stops its clock and gives up its slot from it (D3). The caller cannot know whether the script has other work under way; the crate that runs it does.

### D8. macOS app entitlements

The embedded server binary is signed with the hardened runtime and no entitlements. The engine then fails with `failed to make memory executable`. In the spike neither exception worked alone, and `allow-jit` did not help. This pair did:

- `com.apple.security.cs.allow-unsigned-executable-memory`
- `com.apple.security.cs.disable-library-validation`

They are applied to `Contents/Resources/assistant` only, never to the app itself. They weaken that one process: it could load unsigned libraries. This is accepted because the same server already runs `bash` for the user, and the standalone CLI download has no hardened runtime. The spike used ad-hoc signing, so the release job has to confirm the result with the Developer ID certificate.

If notarization or review rejects this, the macOS app ships without the runtime and `run-code` is absent there. Nothing else depends on it.

### D9. Build one runtime per architecture on a native runner

The precompiler refused to target another CPU architecture. A reusable workflow builds the runtime on x86-64 Linux, arm64 Linux and arm64 macOS runners and hands it to the release, Docker and macOS jobs as an artifact. Linux musl builds get a runtime compiled for the musl triple.

The precompiler defaults to the build machine's CPU features, so every build passes the baseline setting explicitly.

The precompiler has to use the library's Wasmtime: two of the fixes in 51.0.1, for fuel metering and for Spectre guards on bulk memory operations, change the machine code Cranelift emits. Upstream's binaries are built on 51.0.0, so the build script builds the precompiler from the published `eryx-precompile` crate, with the patched `eryx` and the locked dependencies in `third_party/eryx-precompile/Cargo.lock`. Each runtime build therefore also compiles Wasmtime and Cranelift. The result is kept in the target folder for the next build.

Checksums for the two crates and `tzdata` are committed next to the build script. The runtime and standard library have no download of their own: the precompiler carries both. The script records the Wasmtime version in the archive as `wasmtime-version`.

### D10. Track stable Rust

`rust-toolchain.toml` uses `channel = "stable"`, and the workspace sets `rust-version = "1.100"` so an outdated local stable fails with a clear message. CI runs `rustup update stable` first, because runner images can carry an older stable.

The cost is that a new Rust release can turn CI red through new lints on the day it ships. Accepted: the fix is usually small, and staying current was the decision.

### D11. Files are staged, not mounted (P3)

Mounting the workspace would skip every per-path rule. Instead, `files` is expanded with the file tools' confinement, each match is evaluated as `file-read`, and allowed files are copied to `cache/sandbox/runs/<run id>/in`. That folder is mounted read-only at `/workspace`. `/output` is an empty writable mount. After a successful run each output is evaluated as `file-write` and written through the same confined path code as the `file-write` tool.

Limits, in `[permissions.limits]`: `code_max_files = 200`, `code_max_input_mb = 256`, `code_max_output_mb = 64`. The engine caps the size of each file on a mount but not their total, so the crate watches the output folder and stops a run that exceeds the total.

Copies cost time and disk for large inputs. Accepted, because they also give a stable snapshot and make the host files unreachable. This uses the engine's `unstable-vfs` feature, which may change between versions. The exact pin contains that.

Alternative: read-only mounts with denied paths hidden. Rejected, because hiding would be a second implementation of the rules.

### D12. Workflow steps reuse the sandbox with a space identity (P5)

`CodeActionExecutor` implements `WorkflowActionExecutor`. `WorkflowActionInput` gains `step_outputs`, which traversal fills from completed steps, so every action type can use them later.

Its nested calls use a caller built from the space's system identity: not interactive, no user id, so no saved user rules. A workflow outlives its author's session and can be edited by others, so it must not borrow one person's approvals. The organization's rules are the only way to grant it more.

The node is stored in the existing free-form `config`, so there is no route or schema change. Code steps do not take workspace files, because a workflow has no Persona workspace.

### D13. Network is configured per organization; the engine and our crate enforce it (P6)

```toml
[[sandbox.network.hosts]]
host = "homeassistant.local"
private = true
https_ports = [8123]
methods = ["GET"]
paths = ["/api/states"]

[[sandbox.network.hosts.secrets]]
name = "HA_TOKEN"
header = "Authorization"
value_env = "HOME_ASSISTANT_TOKEN"
```

A secret takes `value` or `value_env`, as the other credentials in `org.toml` do, but not both. `value_env` is read when the file loads.

A `host` is a host name, an IP address or `*.` before a name of at least two labels, without scheme, port or path. `methods` takes `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE` and `OPTIONS`, and `paths` takes normalized prefixes that start with `/`, without `*`, `?`, `#`, `%`, empty segments, `.` or `..`. Leaving either out allows all; an empty list is an error. A secret's `name` is an environment variable name, unique across hosts because the code sees one environment. A load error gives the line number and does not quote the line, because it can hold a credential. Listing a host is the owner's permission for all sandboxed code in the organization, so requests do not prompt. `web-fetch` rules do not apply to direct connections, and the documentation has to say so.

An entry that names no port opens HTTPS on 443. `https_ports` and `http_ports` name others, and an entry that has either opens exactly what they say.

#### What the engine enforces

Measured in `crates/sandbox/tests/network_engine.rs` and `network_engine_secrets.rs`, which stay as regression tests:

- An unlisted host is refused before its name is looked up, in any spelling of an address.
- A name is resolved once per connection, and only an address that passed the check is dialled, so a second DNS answer cannot redirect it. Redirects are new connections and are checked the same way.
- The TLS server name has to be the connected host, and the certificate is verified whatever the script sets.
- A host with an HTTP rule, even one without methods or paths, takes only HTTP/1.1 that names it. Every request on a connection is checked, and nothing of a refused write is sent.
- A secret is substituted in headers over TLS only, for its hosts and its header. An echo of it comes back as the placeholder.
- `urllib.request`, `http.client` and `socket` with `ssl` work. `asyncio` streams raise `NotImplementedError`. No third-party client is installed.

#### What the engine does not enforce, and what we add

| Gap | What `crates/sandbox` does |
| --- | --- |
| A host pattern without a port opens every port. | Allow `host:port` for each named port only. |
| A listed host without a rule takes any bytes and any `Host`. | Give every `host:port` an HTTP rule. |
| Nothing ties a port to TLS, so plain HTTP reaches port 443. | Answer the guest's network requests in our own handler, which refuses plaintext on an HTTPS port and TLS on an HTTP port. |
| A host that may resolve to private addresses skips the whole check, link-local and metadata included. | Resolve with our own resolver, which drops those addresses for every host. It is the only check a `private` host gets. |
| The address check misses documentation and IPv6 benchmarking ranges, among others. | The same resolver refuses every non-public range to a host without `private`. |
| Closing a handle as the other kind (TCP or TLS) frees its connection slot and keeps the stream open, past the connection limit. | Pass on only a close of the matching kind. |
| The default `blocked_hosts` patterns refuse a private literal that `private` opens. | Clear them. The list of hosts and the address check decide. |
| A compressed response carries a secret past masking. | Give each host with a secret a credential that is never added. The engine then asks for `identity`, refuses an encoded response and drops `Range`. |
| Output driven through the executor is not scrubbed. | Scrub placeholders from everything a run returns. |

`private` is refused on a `*.` pattern, because it opens one name or address, not a family of names.

Without `private`, the resolver keeps only public addresses: not loopback, RFC 1918, carrier-grade NAT, unique local, reserved, benchmarking or documentation ranges, nor an IPv6 address outside global unicast. No host gets a link-local, metadata, unspecified or multicast address. An IPv4 address inside an IPv6 one counts: mapped, compatible, translated, NAT64, 6to4 and Teredo. The local-use NAT64 prefix is closed whole, because where its IPv4 address sits depends on the network. Only the refused addresses of a name drop out.

Our handler fails closed. It refuses a request of a kind it does not know, a handle it did not see open, a TCP operation on a TLS handle and the reverse, and everything on a connection after one refusal. A host and port named for HTTPS by one entry and HTTP by another is HTTPS.

#### What remains

- A request with no `Host` header passes the engine's check. It names no other site.
- Masking matches whole, verbatim values. A host that receives a secret can return it re-escaped, encoded or in pieces, or store it for another host to return. Only hosts trusted with a secret belong in an entry that has one.
- A `*.` pattern lets the script choose names under that domain, and each lookup reaches the domain's name server.
- Two entries that match the same host and port allow what either allows.
- A prompt-injected script can send workspace data to a listed host. Narrow `methods` and `paths` are the control, and the docs recommend `GET` only.

Alternatives: reusing integration credentials, rejected because they belong to MCP connections and can belong to one user. Running every request through `tools.web_fetch`, which stays the recommended route, but cannot use ordinary Python HTTP code, secrets or other methods.

### D14. Resume uses our own journal (P7)

The nested caller records each completed call in a `sandbox_run_calls` table in `space.db`: run id, order, tool, canonical arguments, result. It is written as each call completes, so a crash keeps it. Limits: 24 hours, 1 MB per run. The 24 hours count from the first recorded call, so a run expires as a whole. The 1 MB (1,048,576 bytes) counts the encoded arguments and results. A run that passes it loses its calls and keeps one empty row, which stops later calls from starting a partial journal. The scheduler's hourly prune sweeps expired runs, and reads ignore them before that.

Eryx has its own replay, but after the first mismatch it runs every later call live, including ones that change state. An LLM's corrected script nearly always differs somewhere, so that would repeat sent messages and writes. Our matching drops read-only results after a mismatch and keeps the rest. `ToolHandler::is_mutating()` decides which is which, and every MCP tool counts as changing state, as it does today. So an MCP read is reused even after new work, which can be stale but never repeats an effect.

Replayed calls do not count towards `code_max_tool_calls` and are marked as replayed in the audit data. File inputs are staged again, and no output was saved by the failed run, so files need no special handling. Backups copy the whole database, so they include the table, as they include stored tool results today.

Approvals no longer need suspension (D3). Turns that survive a restart need a durable orchestrator and are out of scope.

### D15. Skill scripts get their own tool (P8)

`run-skill-script` is separate from `run-code` so rules can match `<skill>/<script>`, which is its primary argument for matching. Skill files are staged read-only at `/skill`, using D11's staging.

Trust follows the source:

| Source | Default | Tools | Network |
| --- | --- | --- | --- |
| Built-in, user, project, installed | Allowed | Callable tools, narrowed by `allowed-tools` | As `run-code` |
| Remote MCP server | Built-in ask rule `run-skill-script(*__*)` | None | None |

Ask rules outrank allow rules, so no configuration lets a remote script run unattended. That matches today's rule for `bash` on remote skill scripts. Remote skills get no tools because their `allowed-tools` is written by the same untrusted server.

A local skill's script can already be pasted into `run-code` by the LLM, so allowing it adds no reach.

### D16. `run-shell` is a second language, not a wrapper around `bash` (P4)

Eryx cannot confine a host process. Its shell is a bash-compatible interpreter compiled to WebAssembly, with commands compiled the same way. So `run-shell` is a new tool beside `bash`, and its description says which one to use: `run-shell` for working on text and data, `bash` for host programs.

It reuses P1 to P3: `CodeSandbox` takes a language, and the limits, `files`, `/output`, nested caller, approvals and audit are the same code. A separate tool, rather than a `language` parameter on `run-code`, lets rules tell the two apart and keeps each description short. Rules for `bash` do not apply, because neither the programs nor the reach are the same.

**Commands.** The shell's built-ins (including `grep` and `xargs`) and its coreutils, plus `awk`, `sed`, `find`, `diff` and `jq` from the engine's command registry. Each is pinned by digest, precompiled per architecture like the runtime, and shipped with its licence text. Nothing is downloaded at run time. `find` alone may start other commands, which `-exec` needs; what it starts shares the run's limits and cannot call tools. Left out: `rg` (13 MB, and `grep` covers it), `git` (GPL, and of little use without the real repository) and `python3` (`run-code` exists).

**Tools** are commands in a `tools.` namespace: `tools.file_read --path notes.md | grep TODO`. The prefix keeps the `bash` tool from clashing with the shell's own `bash`. Arguments can also be passed as `--json`. A failed call exits 1 and a denied call exits 126, each with the reason on stderr.

**Limits.** The `code_*` limits apply. Commands have their own memory pool on top of the shell's, set by `shell_max_command_memory_mb = 128`. The engine adds up to 64 MiB for its own buffers and 64 MiB for `/tmp`, so one run can hold 384 MB.

**Exit codes.** A non-zero exit is an error result, so `/output` is not saved. We keep the shell's normal rule that a pipeline reports its last command, because `pipefail` would break common uses such as `… | head`. The spike showed that this can hide a command that ran out of memory. So stderr is always returned, and a run that hit a memory limit ends as out of memory even when it exits 0. The published engine reports a command refused memory only when the command traps, so the vendored copy reports every refusal.

Shell runs cannot be resumed (D14). The journal needs the script to see typed results again, and shell scripts are short enough to run again.

Alternative: confine the real `bash` with Landlock or Seatbelt. That is worth doing, and would protect coding work that this tool cannot. It shares no code with the engine and differs on each platform, so it needs its own change.

## Phases

Ranked by value against risk.

| Phase | Why this rank | Needs | Done when |
| --- | --- | --- | --- |
| **P0** Stable Rust | Blocks everything and is nearly free | Nothing | CI is green on stable |
| **P1** `run-code` | Useful on every turn with the smallest attack surface. Proves packaging. | P0 | A release on every target passes `assistant sandbox check` |
| **P2** Tools in code | Largest gain: fewer round trips, smaller contexts | P1 | Nested calls are gated on every turn type |
| **P3** Workspace files | Makes real data work practical, with no new permissions | P2 | Path rules hold for inputs and outputs |
| **P4** `run-shell` | LLMs write shell fluently, and it gives unattended turns pipelines that `bash` cannot. Little use without files. | P2, P3 | A scheduled turn runs a pipeline over workspace files on every target |
| **P5** Workflow step | New use for the same engine. First phase with UI. | P2 | A workflow chains HTTP, code and a turn |
| **P6** Network and secrets | Broadest new reach, and `tools.web_fetch` covers most needs | P2 | The refusal tests pass against a local server |
| **P7** Resume | Saves repeated work. Subtle to get right, and nothing depends on it. | P2, P3, P6 | No call that changes state runs twice |
| **P8** Skill scripts | Runs third-party code, so it comes after every control it relies on | P3, P6 | Remote scripts cannot run unattended |

P3, P5 and P6 do not depend on each other and can be built in parallel. P4 needs only P3.

## Risks / Trade-offs

- [Nested calls bypass the permission pipeline] → One caller implementation over `authorize_tool_call`, default-deny opt-in, and a test per turn type (tasks 4.3 and 4.4).
- [Sandbox escape in the engine] → The engine has no host access configured, its exact version is pinned, and `cargo deny` watches its dependencies, Wasmtime among them. An escape would reach the server process, as `bash` does today after approval. `eryx` 0.17.1 alone holds Wasmtime at 51.0.0, so D1's temporary patch moves it to 51.0.2, and `deny.toml` ignores no Wasmtime advisory. While that patch stands, advisories against `eryx` itself have to be checked by hand.
- [Downloads grow by about 29 MB, or 70%] → Accepted for a working feature on every install. P4 adds about 19 MB more. Measure the real figures in 2.9 and 7.2 and record them in the ADR.
- [The LLM picks `run-shell` for work that needs host programs] → The description lists the commands and points to `bash`, and an unknown command's error repeats that.
- [A shell command in the registry is withdrawn or has a vulnerability] → Commands are pinned by digest and cannot reach the host. The digests are updated together with the engine.
- [Engine compile time slows every build] → The spike took 3m18s from nothing, including all its dependencies. `sccache` absorbs it after the first build.
- [Fuel maps to different times on different machines] → It is a work limit. `code_max_active_secs` bounds time.
- [Engine upgrades need a matching runtime] → One version constant drives both. A different major Wasmtime fails to load; a stale patch release may load, so a test compares the runtime with the lock file, and CI's runtime cache is keyed on the precompiler's inputs.
- [A file rule is bypassed by staging] → Inputs and outputs go through the same evaluation and confinement code as the file tools, with tests for denied paths and symlinks (6.2 to 6.4).
- [Data leaves through a listed host] → Off by default, per-host method and path rules, audit events, and documentation that recommends `GET` only (D13).
- [Resume repeats a state change] → Unknown tools count as changing state, and runs with direct network requests cannot be resumed (D14).
- [This change stays open for a long time] → Each phase is released on its own. If a phase is dropped, remove its spec and tasks before archiving.
- [Eryx is abandoned] → `CodeSandbox` is the only seam to reimplement.

## Migration Plan

P7 adds one table to `space.db`. There are no HTTP API changes. Each phase ships in its own release. To roll back for one install, set `deny = ["run-code", "run-shell", "run-skill-script"]`. To roll back for everyone, build without the runtime artifact, which removes the tools.
