#!/usr/bin/env bash
# Build the Python runtime that the sandbox crate embeds:
# a pre-initialised, baseline-CPU build of eryx's CPython with its standard
# library and time zone data.
#
# Usage: build-sandbox-runtime.sh [TARGET_TRIPLE]
#
# The precompiler is built here, from the pinned eryx-precompile crate, so that
# it uses the same Wasmtime as the library (third_party/eryx/README.md). The
# build is kept in the target folder (CARGO_TARGET_DIR if set) for next time.
#
# Writes crates/sandbox/artifact/TARGET_TRIPLE/runtime.tar.gz. The precompiler
# only targets the CPU architecture it runs on, so TARGET_TRIPLE may differ from
# the host in libc (musl) but not in architecture.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
pins=${SANDBOX_RUNTIME_PINS:-$root/scripts/sandbox-runtime.pins}
out=${SANDBOX_RUNTIME_OUT:-$root/crates/sandbox/artifact}

fail() {
  echo "build-sandbox-runtime: $*" >&2
  exit 1
}

# Run from the root so that its toolchain file and cargo settings apply.
host=$(cd "$root" && rustc -vV | sed -n 's/^host: //p')
target=${1:-$host}

version=$(sed -n 's/^eryx = { version = "=\([^"]*\)".*/\1/p' "$root/Cargo.toml")
[ -n "$version" ] || fail "no exact eryx version in Cargo.toml"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if command -v sha256sum >/dev/null; then
  sha256() { sha256sum "$1"; }
else
  sha256() { shasum -a 256 "$1"; }
fi

# fetch URL_PATTERN FILE: download the pinned URL that contains URL_PATTERN and
# check it against its checksum.
fetch() {
  local expected url actual
  read -r expected url <<<"$(grep -F "$1" "$pins" || true)"
  [ -n "$url" ] || fail "no pinned checksum for $1 in $pins"
  curl -sSfL --retry 3 "$url" -o "$2"
  actual=$(sha256 "$2")
  [ "${actual%% *}" = "$expected" ] || fail "checksum of $url does not match $pins"
}

fetch "/eryx-precompile-$version.crate" "$work/eryx-precompile.crate"
fetch "/eryx-$version.crate" "$work/eryx.crate"
fetch "/tzdata/" "$work/tzdata.whl"

mkdir "$work/source" "$work/cache" "$work/runtime" "$work/runtime/site-packages"
tar -xzf "$work/eryx-precompile.crate" -C "$work/source"
tar -xzf "$work/eryx.crate" -C "$work/source"
# The published eryx with its Wasmtime requirements raised, and the dependency
# versions that resolves to.
precompiler=$work/source/eryx-precompile-$version
lock=$root/third_party/eryx-precompile/Cargo.lock
cp "$root/third_party/eryx/Cargo.toml" "$work/source/eryx-$version/Cargo.toml"
cp "$lock" "$precompiler/Cargo.lock"

builds=${CARGO_TARGET_DIR:-$root/target}/sandbox-precompiler
# Without the default `env` feature: it only packs environments, and embeds
# whatever bundler it finds in the user's cache.
(cd "$root" && cargo build --release --locked --no-default-features \
  --manifest-path "$precompiler/Cargo.toml" \
  --target "$host" \
  --target-dir "$builds" \
  --config "patch.crates-io.eryx.path='$work/source/eryx-$version'")

unzip -q "$work/tzdata.whl" -d "$work/runtime/site-packages"

compile=(
  compile --preinit --no-build-inputs
  --cpu-features baseline
  --site-packages "$work/runtime/site-packages"
  -o "$work/runtime/runtime.cwasm"
)
[ "$target" = "$host" ] || compile+=(--target "$target")
# The precompiler unpacks the standard library it embeds under XDG_CACHE_HOME.
(cd "$work" && XDG_CACHE_HOME="$work/cache" "$builds/$host/release/eryx-precompile" "${compile[@]}")
cp -R "$work/cache/eryx/"python-stdlib-* "$work/runtime/python-stdlib"
# Which Wasmtime compiled the runtime: the runtime itself only records "51".
grep -A1 '^name = "wasmtime"$' "$lock" | sed -n 's/^version = "\(.*\)"$/\1/p' \
  >"$work/runtime/wasmtime-version"

mkdir -p "$out/$target"
# COPYFILE_DISABLE keeps macOS tar from adding AppleDouble entries.
COPYFILE_DISABLE=1 tar -czf "$out/$target/runtime.tar.gz.tmp" -C "$work/runtime" \
  runtime.cwasm python-stdlib site-packages wasmtime-version
mv "$out/$target/runtime.tar.gz.tmp" "$out/$target/runtime.tar.gz"
echo "Wrote $out/$target/runtime.tar.gz"
