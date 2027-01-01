#!/usr/bin/env bash
# Build the Python runtime that the sandbox crate embeds:
# a pre-initialised, baseline-CPU build of eryx's CPython with its standard
# library and time zone data.
#
# Usage: build-sandbox-runtime.sh [TARGET_TRIPLE]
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

arch=$(uname -m)
[ "$arch" = arm64 ] && arch=aarch64
case $(uname -s) in
  Linux) host=$arch-unknown-linux-gnu ;;
  Darwin) host=$arch-apple-darwin ;;
  *) fail "unsupported host $(uname -s)" ;;
esac
target=${1:-$(rustc -vV | sed -n 's/^host: //p')}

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

fetch "/eryx-precompile-v$version/eryx-precompile-$host.tar.xz" "$work/precompiler.tar.xz"
fetch "/tzdata/" "$work/tzdata.whl"

mkdir "$work/tool" "$work/cache" "$work/runtime" "$work/runtime/site-packages"
tar -xJf "$work/precompiler.tar.xz" -C "$work/tool"
unzip -q "$work/tzdata.whl" -d "$work/runtime/site-packages"

compile=(
  compile --preinit --no-build-inputs
  --cpu-features baseline
  --site-packages "$work/runtime/site-packages"
  -o "$work/runtime/runtime.cwasm"
)
[ "$target" = "$host" ] || compile+=(--target "$target")
# The precompiler unpacks the standard library it embeds under XDG_CACHE_HOME.
(cd "$work" && XDG_CACHE_HOME="$work/cache" "$work/tool/eryx-precompile-$host/eryx-precompile" "${compile[@]}")
cp -R "$work/cache/eryx/"python-stdlib-* "$work/runtime/python-stdlib"

mkdir -p "$out/$target"
# COPYFILE_DISABLE keeps macOS tar from adding AppleDouble entries.
COPYFILE_DISABLE=1 tar -czf "$out/$target/runtime.tar.gz.tmp" -C "$work/runtime" \
  runtime.cwasm python-stdlib site-packages
mv "$out/$target/runtime.tar.gz.tmp" "$out/$target/runtime.tar.gz"
echo "Wrote $out/$target/runtime.tar.gz"
