#!/usr/bin/env bash
# Build what the sandbox crate embeds, for a baseline CPU: a pre-initialised
# build of eryx's CPython with its standard library and time zone data, and
# eryx's shell with the commands it runs. Each archive holds its licence notices.
#
# Usage: build-sandbox-runtime.sh [TARGET_TRIPLE]
#
# The precompiler is built here, from the pinned eryx-precompile crate, so that
# it uses the same Wasmtime as the library (third_party/eryx/README.md). The
# build is kept in the target folder (CARGO_TARGET_DIR if set) for next time.
#
# Writes runtime.tar.zst and shell.tar.zst to
# crates/sandbox/artifact/TARGET_TRIPLE. The precompiler only targets the CPU
# architecture it runs on, so TARGET_TRIPLE may differ from the host in libc
# (musl) but not in architecture.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
pins=${SANDBOX_RUNTIME_PINS:-$root/scripts/sandbox-runtime.pins}
shell_pins=${SANDBOX_SHELL_PINS:-$root/scripts/sandbox-shell.pins}
out=${SANDBOX_RUNTIME_OUT:-$root/crates/sandbox/artifact}

fail() {
  echo "build-sandbox-runtime: $*" >&2
  exit 1
}

command -v zstd >/dev/null || fail "zstd is not installed"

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

# download URL FILE: ghcr.io wants a token, which it gives to anyone.
download() {
  local auth=() token
  if [[ $1 =~ ^https://ghcr\.io/v2/(.+)/blobs/ ]]; then
    token=$(curl -sSf --retry 3 "https://ghcr.io/token?scope=repository:${BASH_REMATCH[1]}:pull" |
      sed -n 's/.*"token":"\([^"]*\)".*/\1/p')
    auth=(-H "Authorization: Bearer $token")
  fi
  curl -sSfL --retry 3 ${auth[@]+"${auth[@]}"} "$1" -o "$2"
}

# verified SHA256 URL FILE: download URL and check it against its checksum.
verified() {
  local actual
  download "$2" "$3"
  actual=$(sha256 "$3")
  [ "${actual%% *}" = "$1" ] || fail "checksum of $2 does not match its pin"
}

# fetch URL_PATTERN FILE: the pinned URL that contains URL_PATTERN.
fetch() {
  local expected url
  read -r expected url <<<"$(grep -F "$1" "$pins" || true)"
  [ -n "$url" ] || fail "no pinned checksum for $1 in $pins"
  verified "$expected" "$url" "$2"
}

fetch "/eryx-precompile-$version.crate" "$work/eryx-precompile.crate"
fetch "/eryx-$version.crate" "$work/eryx.crate"
fetch "/tzdata/" "$work/tzdata.whl"
fetch "/eryx-v$version/runtime-python.notices.md" "$work/runtime-python.notices.md"
fetch "/eryx-v$version/LICENSE-APACHE" "$work/LICENSE-APACHE"
fetch "/eryx-v$version/LICENSE-MIT" "$work/LICENSE-MIT"
mkdir "$work/shell-inputs"
while read -r expected url name; do
  case $expected in '' | '#'*) continue ;; esac
  case $name in '' | */*) fail "no file name for $url in $shell_pins" ;; esac
  verified "$expected" "$url" "$work/shell-inputs/$name"
done <"$shell_pins"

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
# CPython and what it is linked with, eryx itself, and the time zone data.
{
  cat "$work/runtime-python.notices.md"
  printf '\n# eryx %s\n\n' "$version"
  cat "$work/LICENSE-MIT" "$work/LICENSE-APACHE"
  printf '\n# tzdata\n\n'
  find "$work/runtime/site-packages"/tzdata-*.dist-info/licenses -type f |
    LC_ALL=C sort | while read -r licence; do cat "$licence"; done
} >"$work/runtime/THIRD-PARTY-NOTICES.md"

cross=()
[ "$target" = "$host" ] || cross=(--target "$target")
# precompile [INPUT] OPTION...
# The precompiler unpacks the standard library it embeds under XDG_CACHE_HOME.
precompile() {
  (cd "$work" && XDG_CACHE_HOME="$work/cache" "$builds/$host/release/eryx-precompile" \
    compile "$@" --cpu-features baseline ${cross[@]+"${cross[@]}"})
}

precompile --preinit --no-build-inputs \
  --site-packages "$work/runtime/site-packages" \
  -o "$work/runtime/runtime.cwasm"
cp -R "$work/cache/eryx/"python-stdlib-* "$work/runtime/python-stdlib"
# Which Wasmtime compiled the runtime: the runtime itself only records "51".
grep -A1 '^name = "wasmtime"$' "$lock" | sed -n 's/^version = "\(.*\)"$/\1/p' \
  >"$work/runtime/wasmtime-version"

mkdir -p "$work/shell/commands"
precompile "$work/shell-inputs/shell.wasm" --language shell -o "$work/shell/shell.cwasm"
# A command takes no language: stamped with one, it does not load as a command.
for wasm in "$work"/shell-inputs/*.wasm; do
  name=$(basename "$wasm" .wasm)
  [ "$name" = shell ] || precompile "$wasm" -o "$work/shell/commands/$name.cwasm"
done
for notices in "$work"/shell-inputs/*.notices.md; do
  printf '# %s\n\n' "$(basename "$notices" .notices.md)"
  cat "$notices"
  echo
done >"$work/shell/THIRD-PARTY-NOTICES.md"
cp "$work/runtime/wasmtime-version" "$work/shell/"

# pack NAME FILE...: write NAME.tar.zst from the folder of that name.
pack() {
  local archive=$out/$target/$1.tar.zst folder=$work/$1
  shift
  # COPYFILE_DISABLE keeps macOS tar from adding AppleDouble entries.
  # From a pipe, level 19 needs only 8 MB to unpack.
  COPYFILE_DISABLE=1 tar -cf - -C "$folder" "$@" | zstd -19 -q -c >"$archive.tmp"
  mv "$archive.tmp" "$archive"
  echo "Wrote $archive"
}

mkdir -p "$out/$target"
pack runtime runtime.cwasm python-stdlib site-packages THIRD-PARTY-NOTICES.md wasmtime-version
pack shell shell.cwasm commands THIRD-PARTY-NOTICES.md wasmtime-version
