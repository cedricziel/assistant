---
name: ci-organization
model: sonnet
description: >
  CI organization principles and workflow structure for this project. Use whenever modifying,
  adding, or reviewing GitHub Actions workflows — including adding jobs, changing job order,
  updating action versions, modifying cache keys, adding build targets, or debugging CI failures.
---

## Workflow Files

| File                                    | Trigger                                   | Purpose                                                                                         |
| --------------------------------------- | ----------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `.github/workflows/app-store.yml`       | `release: released` / `workflow_dispatch` | Submit a promoted release's TestFlight build to App Review (`fastlane ios submit`)              |
| `.github/workflows/ci.yml`              | push/PR to `main`                         | Check, test, lint, format, visual regression, integration smoke                                 |
| `.github/workflows/docker.yml`          | `workflow_dispatch`                       | Manual Docker build from source (dev/tag builds)                                                |
| `.github/workflows/mutation-report.yml` | weekly / `workflow_dispatch`              | `cargo mutants` on auth, permissions, interfaces and storage. Lists the code changes no test notices; never blocks a merge |
| `.github/workflows/release-please.yml`  | push to `main`                            | Release automation → binary matrix → Docker → OS packages → package repo                        |
| `.github/workflows/sandbox-runtime.yml` | `workflow_call` / `workflow_dispatch`     | Build the sandbox runtime for every release target on native runners                            |
| `.github/workflows/server-binaries.yml` | `workflow_call`                           | Build the Linux server binaries and run `sandbox check` on each                                 |
| `.github/workflows/server-binary-check.yml`| PR (paths) / `workflow_dispatch`          | The release's server builds and checks, without publishing                                      |
| `.github/workflows/supply-chain.yml`    | push/PR/weekly                            | `cargo deny --workspace check`, `cargo machete --with-metadata`, OSV scan of `app/pubspec.lock` |

## CI Job Structure (`ci.yml`)

Jobs run in parallel. Order of gates (fast → slow):

1. **format** — `cargo fmt --all -- --check`. No apt deps, no cache needed. Fails fastest.
2. **lint** — `cargo clippy --workspace --all-features -- -D warnings`, then the same for test targets. Replaces the former separate `cargo check --all-features` job; clippy type-checks everything `check` did. Requires `protobuf-compiler ffmpeg`.
3. **test** — `cargo test --workspace`.
4. **visual-regression** — Playwright screenshot tests against the Flutter SPA served by the embedded binary. The Flutter web build comes from the `build-flutter-web` job (artifact `flutter-web-build`); cargo itself never runs Flutter. `continue-on-error: true`.
5. **integration** — Smoke tests against live Ollama. `continue-on-error: true`, `timeout-minutes: 45`.
6. **release-scripts** — `python3 -m unittest discover -s scripts` and the Ruby tests in `app/fastlane/test/`, one step per file. No apt deps.

## Principles

### Cargo cache key

```yaml
key: ${{ runner.os }}-cargo-${{ hashFiles('**/Cargo.lock') }}
restore-keys: ${{ runner.os }}-cargo-
```

Always hash `**/Cargo.lock`. Cross-compile jobs add the target to the key prefix:
`${{ runner.os }}-${{ matrix.target }}-cargo-`.

### System dependencies (Linux)

```sh
sudo apt-get update -y && sudo apt-get install -y protobuf-compiler ffmpeg
```

`protobuf-compiler` is required for `--all-features` (signal feature uses protobuf). `ffmpeg` is needed for transcription. macOS uses `brew install protobuf`.

### Feature coverage

The lint job passes `--all-features`, so optional features such as `signal` are linted by the single workspace clippy run. Do not add per-feature clippy steps.

A second clippy step lints test targets with `--tests` and allows `unwrap_used`, `expect_used`, `panic` and `unimplemented` there. `clippy.toml`'s `allow-*-in-tests` options cannot replace those flags: they do not cover test helper functions or `tests/` files.

### Concurrency (cancel stale PR runs, never cancel main)

```yaml
concurrency:
  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.ref }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```

A merged PR's `closed` event runs with `github.ref` set to `refs/heads/main`. Any workflow
that listens for `closed` must group by PR number, or its run replaces `main`'s pending run.

### Toolchain versions

Rust tracks current stable (`rust-toolchain.toml`), and `rust-version` in `[workspace.package]` is the floor. A runner image can carry an older stable, so every job that runs cargo first runs `rustup toolchain install stable --no-self-update --component clippy,rustfmt`; `rustup show` does not update.

Flutter is pinned to an exact version in one place: `environment.flutter` in `app/pubspec.yaml` (for example `flutter: 3.50.1`, never a range). Every `subosito/flutter-action` step reads it with `flutter-version-file: app/pubspec.yaml`; do not add `flutter-version` or `channel` next to it, because the action rejects a version together with a version file. A floating version breaks `flutter analyze --fatal-infos` as soon as a new stable release adds deprecations (3.50 deprecated `package:flutter/material.dart`). To upgrade, change the pubspec pin together with the code changes the new release needs.

`visual-regression` runs on `ubuntu-24.04` because Playwright has no Chromium build for Ubuntu 26.04. Move it back to `ubuntu-latest` only after upgrading Playwright to a version that supports it, and expect screenshot baselines to change.

### Setup composite action and path-gated required checks

`.github/actions/sandbox-runtime` builds or restores the Python runtime `assistant-sandbox` embeds. Jobs that run the workspace tests use it and set `ASSISTANT_REQUIRE_SANDBOX=1`, so the sandbox tests cannot skip there.

Rust jobs in `ci.yml` share `.github/actions/setup-rust` (toolchain, mold, apt deps, `Swatinem/rust-cache`); pass `cache-key`, and `system-deps: "false"` to skip apt. Add new Rust jobs through it instead of repeating the steps.

`Analyze & Test` in `flutter.yml` is a required check, so the workflow has no `paths:` filter. The job always runs; `dorny/paths-filter` decides whether its steps and the macOS, iOS, `Build Windows` and `Test Windows` jobs run. `Build Windows` builds the installer, then installs, updates, smoke-tests and uninstalls the app. Keep the job name unchanged and never add a workflow-level `paths:` filter there.

### PRs on any base (stacked PRs)

`pull_request` triggers have no `branches:` filter. The repo merges native `gh stack` stacks, whose upper PRs target another PR's branch, and a `branches: [main]` filter would skip CI on them. Checks attach to the head SHA, so they still count after GitHub retargets a PR to `main`. Do not re-add the filter.

### Soft failures

`visual-regression` and `integration` use `continue-on-error: true` — they are informational and depend on external services (Ollama, Playwright). Do not make them blocking.

### Upload all job artifacts

Every job that produces output files **must** upload them as artifacts using `actions/upload-artifact@v7`. This applies to:

- Test reports (HTML, JUnit, etc.)
- Built binaries
- Diff images / screenshots
- Packages (`.deb`, `.rpm`, `.apk`)

Use `if: always()` for reports so they're available even on failure:

```yaml
- name: Upload test report
  if: always()
  uses: actions/upload-artifact@v7
  with:
    name: my-report
    path: path/to/report/
    retention-days: 14
```

For binaries passed between jobs (e.g. build → docker), use `retention-days: 1` since they are transient.

### Skip on closed PRs

All non-cleanup jobs guard with:

```yaml
if: github.event.action != 'closed'
```

## Release Workflow (`release-please.yml`)

Job dependency chain:

```
release-please → sandbox-runtime → server-binaries (4 Linux targets, each checked) → publish-binaries
                                                                                    → build-docker
                                                                                    → build-packages → publish-repo
                                 → build-flutter-desktop (macOS app and CLI)
```

- **sandbox-runtime**: calls `sandbox-runtime.yml`. `docker.yml` calls it too.
- **server-binaries**: calls `server-binaries.yml`, which builds linux gnu/musl x86_64/aarch64 (`cross` for musl) and checks each archive on a runner of its architecture. It publishes nothing; `publish-binaries` uploads the archives. macOS arm64 is built by `build-flutter-desktop`. `docker.yml` calls it for the musl targets.
- **build-docker**: downloads pre-built musl artifacts from `server-binaries` — does **not** rebuild from source. Multi-arch (amd64 + arm64), Alpine image via `docker/Dockerfile.assistant-alpine`.
- **build-packages**: produces `.deb`, `.rpm`, `.apk` via `nfpm`.
- **publish-repo**: orphan-commit strategy on `gh-pages` to keep APT/YUM/APK indices small.
- Every job that compiles a released binary uses `.github/actions/download-sandbox-runtimes`, which downloads the runtimes into `crates/sandbox/artifact` and sets `ASSISTANT_REQUIRE_SANDBOX=1`, so a missing runtime fails the build. `Cross.toml` passes the variable into the `cross` container. A new release target also needs a runtime in `sandbox-runtime.yml`.
- **Sandbox check**: every shipped server binary passes `scripts/check-server-binary.sh` before it is published: in `server-binaries.yml`, before the macOS CLI tarball, and, on the signed copy in the app, before notarization. `scripts/test_check_server_binary.py` fails if a workflow compiles a release server without it.
- **The hardened runtime is not enforced on GitHub's macOS runners** (System Integrity Protection is disabled there). A check of a signed server therefore passes even with an entitlement missing, both in `server-binary-check.yml` and before notarization in the release. `app/fastlane/test/macos_signing_test.rb` pins which entitlements are used. To prove that they work, run the `macos-server-signed-adhoc` artifact of `server-binary-check.yml` on a Mac with SIP enabled.
- `app/fastlane/lib/macos_signing.rb` signs the macOS bundle, with the entitlements each part gets, and checks the signed server.
- **build-flutter-windows**: needs only `release-please`; builds the Windows installer and a portable ZIP on `windows-2025` and uploads both to the release.
- **release-checksums**: runs after `build-flutter-desktop` (macOS) and `build-flutter-windows`, even if one fails; uploads `checksums.sha256` for the `assistant-app-*` files, which the apps use to verify updates.
- Releases are cut as pre-releases (`"prerelease": true` in `release-please-config.json`); promoting one to a full release triggers `app-store.yml`.

## Action Version Pins

Every `uses:` is pinned to a full commit SHA with the version as a trailing comment (`uses: actions/checkout@<sha> # v7`). Resolve the SHA of the tag when adding or bumping an action; Dependabot keeps the comment in sync. The versions below are the tags to resolve:

| Action                       | Version   |
| ---------------------------- | --------- |
| `actions/checkout`           | `@v6`     |
| `actions/cache`              | `@v5`     |
| `actions/upload-artifact`    | `@v7`     |
| `actions/download-artifact`  | `@v8`     |
| `actions/setup-node`         | `@v6`     |
| `actions/github-script`      | `@v8`     |
| `dtolnay/rust-toolchain`     | `@stable` |
| `docker/build-push-action`   | `@v7`     |
| `docker/login-action`        | `@v4`     |
| `docker/metadata-action`     | `@v6`     |
| `docker/setup-buildx-action` | `@v4`     |
| `docker/setup-qemu-action`   | `@v4`     |
