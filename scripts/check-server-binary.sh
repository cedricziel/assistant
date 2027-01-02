#!/usr/bin/env bash
# Check that a server binary about to be shipped can run sandboxed code.
#
# Usage: check-server-binary.sh BINARY
#
# Runs `BINARY sandbox check` with an empty environment and a scratch HOME, and
# fails unless it says "sandbox ok". A binary built without the sandbox runtime
# fails here.
set -euo pipefail

fail() {
  echo "check-server-binary: $*" >&2
  exit 1
}

[ $# -eq 1 ] || fail "usage: check-server-binary.sh BINARY"
binary=$1
[ -f "$binary" ] && [ -x "$binary" ] || fail "$binary is not an executable file"
case $binary in
  /*) ;;
  *) binary=$PWD/$binary ;;
esac

home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT

if ! output=$(env -i HOME="$home" "$binary" sandbox check 2>&1); then
  echo "$output" >&2
  fail "$binary cannot run sandboxed code"
fi
echo "$output"
grep -qx "sandbox ok" <<<"$output" || fail "$binary did not say 'sandbox ok'"
