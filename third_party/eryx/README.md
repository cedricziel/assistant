# eryx 0.17.1, on Wasmtime 51.0.2

A temporary copy of the [published `eryx` 0.17.1
crate](https://crates.io/crates/eryx/0.17.1), used through `[patch.crates-io]`
in the root `Cargo.toml`.

## Why

`eryx` 0.17.1 pins `wasmtime-environ = "=51.0.0"`, which holds all of Wasmtime
at 51.0.0. That release has security advisories that 51.0.1 and 51.0.2 fix.

It also carries one code change, which `run-shell` needs:
`ExecuteBuilder::with_memory_refusals`. A shell command that is refused memory
can handle it and exit, and the script around it can then succeed with part of
its output missing. The published crate reports a refusal only when the command
traps, so the host cannot tell.

## What differs from the published crate

- `Cargo.toml`: every `wasmtime*` requirement is 51.0.2 instead of 51.0.0.
  `adapters/wasi_snapshot_preview1.command.wasm` stays the published one:
  Wasmtime 51.0.2's differs only in its debug names.
- `src/process.rs` and `src/wasm.rs`: the changes in
  `../eryx-memory-refusals.patch`. They are host code only, so the precompiled
  guests are the published ones.
- Left out, because the library build never reads them: `tests/`, `examples/`,
  `benches/`, `python-stdlib.tar.zst`, `Cargo.lock`, `Cargo.toml.orig` and
  `.cargo_vcs_info.json`.
- Added: upstream's licence texts (`MIT OR Apache-2.0`), and this file in place
  of upstream's `README.md`.

`scripts/test_vendored_eryx.py` downloads the published crate, checks it against
the checksum in `scripts/sandbox-runtime.pins`, and fails on any other
difference.

`scripts/build-sandbox-runtime.sh` builds the precompiler against the published
crate with this `Cargo.toml` copied over it, so the precompiler and the library
use the same requirements. Its locked dependencies are in
`third_party/eryx-precompile/Cargo.lock`.

## When to delete

As soon as an `eryx` release accepts Wasmtime 51.0.2 or later and reports a
command refused memory:

1. Move `eryx` to that release and remove the `[patch.crates-io]` entry and the
   `exclude` line from the root `Cargo.toml`.
2. Delete `third_party/eryx`, `third_party/eryx-precompile`,
   `third_party/eryx-memory-refusals.patch`, `third_party/.ignore` and `scripts/test_vendored_eryx.py`, and drop them from
   the cache key in `.github/actions/sandbox-runtime`.
3. In `scripts/build-sandbox-runtime.sh`, either download upstream's
   `eryx-precompile` binary again or keep building it from the crate without
   the patch. A downloaded binary brings no lock file, so the
   `wasmtime-version` stamp and `crates/sandbox/tests/engine_version.rs` need
   another source for the precompiler's Wasmtime version.

Until then, `cargo deny` does not see advisories filed against `eryx` itself,
because it skips path dependencies. Check
<https://github.com/eryx-org/eryx/security/advisories> when updating
dependencies.
