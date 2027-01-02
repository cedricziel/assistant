# ADR 0029: Sandboxed Code Runs in Eryx, Embedded Behind `CodeSandbox`

**Status**: Accepted
**Date**: 2027-01-02
**Builds on**: [ADR-0009](adr-0009-testability-architecture.md)

## Context

The assistant should be able to compute with Python without a shell approval and without reaching the host. It ships as a single binary and inside a macOS app, so it cannot require a container runtime or a second service.

The full design, including the later phases, is in `openspec/changes/sandboxed-code-execution/`.

## Decision

### Engine

**Embed [Eryx](https://github.com/eryx-org/eryx), CPython compiled to WebAssembly on Wasmtime, in `crates/sandbox`.** `assistant-core` defines the `CodeSandbox` trait with plain request and outcome types, and no Eryx type appears outside the crate.

Eryx gives real CPython, async host callbacks, fuel limits and a Rust API. It is pre-1.0 and mostly one maintainer's work, so the trait is the way out. The version is pinned exactly, because a precompiled runtime loads only in the engine that built it.

`eryx` 0.17.1 holds Wasmtime at a release with open advisories. Until an Eryx release accepts Wasmtime 51.0.2, `[patch.crates-io]` points at `third_party/eryx`, the published crate with the Wasmtime requirements raised and one code change, `third_party/eryx-memory-refusals.patch`: it tells the host when a shell command was refused memory (see Limits). `third_party/eryx/README.md` says when and how to delete it.

A run gets no network, no environment and no host files beyond the read-only standard library and time zone data. Each run starts a fresh interpreter, reseeds `random` (the pre-initialised runtime carries the seed with it) and gets an empty in-memory `/data` and `/tmp`.

The crate enables Eryx's `unstable-vfs` feature, because Eryx limits open host files only with it. File descriptors are shared with the whole server, and without the limit one script could take all of them. The two scratch folders come with that feature.

Alternatives:

- **Containers** need a Docker daemon next to the server.
- **OS sandboxes around `bash`** differ on each platform and give no typed way to call tools.
- **Eryx's gRPC server** is another service to run. It remains the fallback if embedding fails on a target.
- **Eryx's MCP server** works through `[mcp]` with no code, but its tool calls would skip the permission pipeline.

### Runtime

`make sandbox-runtime` builds a pre-initialised runtime for the baseline CPU, one per target, and the binary embeds it. Pre-initialisation takes a run from 155 ms to about 1 ms. The build compiles the precompiler from the published `eryx-precompile` crate with the same Wasmtime as the library, and checks every download against `scripts/sandbox-runtime.pins`.

The same command writes a second archive, `shell.tar.zst`, for the shell: eryx's shell and coreutils from its 0.17.1 release, and `awk`, `sed`, `find`, `diff` and `jq` from [eryx-recipes](https://github.com/eryx-org/eryx-recipes), each precompiled for the baseline CPU. `scripts/sandbox-shell.pins` holds the checksum of every one of them and of its licence notices, which go into the archive's `THIRD-PARTY-NOTICES.md`.

On first use the server extracts the runtime to `<install root>/cache/sandbox/<hash>/`. Before a process loads it, it compares every file with the embedded copy, because loading executes the file as native code. Eryx's `embedded` feature is not used: it extracts into the user's home cache folder.

### Limits

| Limit                      | Default               | Enforced by                                    |
| -------------------------- | --------------------- | ---------------------------------------------- |
| Instructions               | 50 billion            | Wasmtime fuel                                  |
| Active time                | 120 s                 | A clock in `crates/sandbox`                    |
| Total time                 | 1,800 s               | A timeout around the run, waits included       |
| Memory                     | 128 MiB               | The guest's memory limiter                     |
| Memory of shell commands   | 128 MiB together      | Eryx's pool for child processes                |
| Scratch folders            | 16 MiB, 1,024 entries | Eryx's virtual filesystem                      |
| Open host files            | 32 for each run       | Eryx's virtual filesystem                      |
| Calls from code            | 100 for each run      | The nested-call gate in `crates/runtime`       |
| `result`                   | 1 MB of JSON          | `crates/sandbox`, before it parses             |
| Running runs (all orgs)    | 4                     | A semaphore; a run waits up to 30 s for a slot |
| Unfinished runs (all orgs) | 6                     | A semaphore; a further run is refused          |

Eryx's own timeouts are off, because they count time spent waiting for an approval. Fuel does not count waiting, so it cannot bound time on its own. The crate keeps two clocks of its own:

- **Active time** stops only while the guest is idle and every call the host has let through waits for a person. A run that waits that way also gives up its running slot.
- **Total time** never stops. Without it, 100 calls that each wait 10 minutes could keep a run for 17 hours.

A shell run ends as out of memory when the shell or any command it starts is refused memory, even when the script goes on and exits 0. A command can run out, say so and exit, and the pipeline then succeeds with part of its output missing. The published engine reports a refusal only when the command traps, which is why `third_party/eryx` is patched. The run keeps what it wrote.

A run stopped for instructions or time returns no output, because the engine returns none. The same holds for a script that takes the interpreter down, such as with `os._exit`.

The guest runs inside the caller's future, so dropping the future stops it. The guest yields at least every 10 ms. A bulk copy still holds the thread until it ends.

The per-run limits come from `[permissions.limits]` in `org.toml`. The process-wide values come from `[sandbox]` in `server.toml`. Nothing is set aside for any organization, so one can use every slot. A cap for each organization is open (task 3.12).

Memory is what the caps really bound. On x86-64 glibc, the worst script found makes one run hold 590 MB, and six unfinished runs 3.6 GB (one run, multiplied). The design (D3) lists how each figure was got and what raising a setting costs.

A script reaches tools only through the caller's permission pipeline. `run-code` offers a script its tools as `tools.<name>(…)`, and `run-shell` as `tools.<name>` commands.

### macOS exceptions

The server binary inside the macOS app is signed with the hardened runtime, under which the engine cannot make memory executable. In a spike with an ad-hoc signature, these two entitlements together were enough, and neither alone:

- `com.apple.security.cs.allow-unsigned-executable-memory`
- `com.apple.security.cs.disable-library-validation`

They apply to `Contents/Resources/assistant` only, never to the app. They let that one process load unsigned libraries, which is accepted because the same server already runs `bash` for the user. CI cannot confirm them. GitHub's macOS runners have System Integrity Protection disabled and do not enforce the hardened runtime, so a missing entitlement passes every check there. A change to them has to be tried on a Mac with it enabled. No release has yet been signed with the Developer ID certificate and notarized with them. If notarization rejects them, the macOS app ships without the runtime and has no `run-code`.

## Measurements

Release binary for x86-64 Linux (glibc), built with Rust 1.101.0 and `-j 6` on a busy 12-thread machine, without the web UI and without a compiler cache. "Before" is the last `main` without `crates/sandbox` (`c0099d10`), "after" is `main` on 2027-01-02 (`59bbdbe5`). The difference includes the other changes merged in those hours.

|                           | Before   | After    | Change          |
| ------------------------- | -------- | -------- | --------------- |
| Binary                    | 69.6 MB  | 120.5 MB | +50.9 MB (+73%) |
| Binary, gzip              | 25.9 MB  | 58.6 MB  | +32.7 MB        |
| Clean release build, wall | 11.4 min | 12.5 min | +1.2 min (+10%) |
| Clean release build, CPU  | 42 min   | 62 min   | +20 min (+48%)  |

About 24 MB of the growth is the embedded runtime. Per target, the compressed archive is:

| Target                      | Runtime archive |
| --------------------------- | --------------- |
| x86-64 Linux, glibc or musl | 23.8 MB         |
| arm64 Linux, glibc or musl  | 22.5 MB         |
| arm64 macOS                 | 22.4 MB         |

The table above was measured with the runtime compressed with gzip. Both archives are now compressed with `zstd -19`, which the engine already links. Measured on x86-64 Linux (glibc):

| Archive | Unpacked | gzip    | `zstd -19` | Unpack time, gzip to zstd |
| ------- | -------- | ------- | ---------- | ------------------------- |
| Runtime | 71.6 MB  | 23.8 MB | 17.7 MB    | 194 ms to 93 ms           |
| Shell   | 58.4 MB  | 21.8 MB | 15.6 MB    | 180 ms to 51 ms           |

The archives that CI builds for other targets:

| Target            | Runtime | Shell   |
| ----------------- | ------- | ------- |
| arm64 Linux, musl | 16.5 MB | 13.6 MB |
| arm64 macOS       | 16.6 MB | 13.9 MB |

A longer window (`--long=27`) saves another 2.1 MB in total, but unpacking then needs a buffer as large as the archive unpacked, up to 72 MB, on every start instead of 8 MB.

The shell archive adds its size to the binary, and about the same to a release download, because it is compressed already. Both archives hold the licence texts of what is in them, which `assistant sandbox notices` prints, so every release binary carries them.

`coreutils` is the largest part, 18.7 MB unpacked, then the shell itself with 13.9 MB, `find` with 8.6 MB and `sed` with 7.7 MB. The other targets are not measured, because the precompiler only compiles for the architecture it runs on.

The server loads the runtime and the shell when it starts. What the shell adds to that, on x86-64 Linux (glibc), release build without LTO, on a busy 8-thread machine (load average 15 to 18), medians:

|                                          | Python alone | With the shell |
| ---------------------------------------- | ------------ | -------------- |
| Load, files already extracted (7 starts) | 164 ms       | 251 ms         |
| Load, first start (5 starts)             | 207 ms       | 304 ms         |
| Resident memory after loading            | 54 MB        | 72 MB          |
| Resident memory after a run of each      | 58 MB        | 84 MB          |
| Extracted files                          | 42 MB        | 73 MB          |

About 17 MB of the 18 MB after loading is file-backed, so the system can take it back. That is small enough to load the shell at start rather than on its first use.

Building the runtime takes 6 to 9 minutes for each of the three architectures on GitHub's runners, most of it compiling the precompiler. CI caches the result until the engine or its pins change.

## Consequences

- Downloads grow by about 33 MB, and a build with an empty cache takes more CPU time.
- A new engine version needs a new runtime, new checksums and a fresh look at `deny.toml`.
- While `eryx` is a path dependency, `cargo deny` does not check advisories filed against it.
- A build without the runtime has no sandbox. Release builds set `ASSISTANT_REQUIRE_SANDBOX=1`, which turns a missing runtime into a build error.
- Separate sandbox worker processes are deferred. Revisit if a sandbox escape is published for the engine, or if a run is shown to harm other turns.
