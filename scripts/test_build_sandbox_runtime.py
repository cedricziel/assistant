"""build-sandbox-runtime.sh, run against a fake precompiler served from files."""

import hashlib
import io
import os
import platform
import re
import subprocess
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "build-sandbox-runtime.sh"
PINS = ROOT / "scripts" / "sandbox-runtime.pins"
ERYX_VERSION = re.search(
    r'^eryx = \{ version = "=([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M
).group(1)
LOCK = ROOT / "third_party" / "eryx-precompile" / "Cargo.lock"
VENDORED_MANIFEST = ROOT / "third_party" / "eryx" / "Cargo.toml"

FAKE_PRECOMPILER = """#!/bin/sh
echo "$@" > "$MARKER"
while [ $# -gt 0 ]; do [ "$1" = -o ] && out=$2; shift; done
mkdir -p "$XDG_CACHE_HOME/eryx/python-stdlib-fake/encodings"
echo stdlib > "$XDG_CACHE_HOME/eryx/python-stdlib-fake/encodings/__init__.py"
echo native > "$out"
"""

# Stands in for `cargo build`: keeps what it was asked to build and from what,
# and puts the fake precompiler where the real one would be.
FAKE_CARGO = """#!/usr/bin/env python3
import os, shutil, sys
from pathlib import Path

args = sys.argv[1:]
def value(flag):
    return args[args.index(flag) + 1]
seen = Path(os.environ["SEEN"])
seen.mkdir()
(seen / "args").write_text("\\n".join(args))
manifest = Path(value("--manifest-path"))
shutil.copy(manifest.parent / "Cargo.lock", seen / "Cargo.lock")
patched = Path(value("--config").split("=", 1)[1].strip("'"))
shutil.copy(patched / "Cargo.toml", seen / "eryx.toml")
built = Path(value("--target-dir")) / value("--target") / "release"
built.mkdir(parents=True, exist_ok=True)
shutil.copy(os.environ["FAKE_PRECOMPILER"], built / "eryx-precompile")
"""


def host_triple():
    arch = {"arm64": "aarch64", "AMD64": "x86_64"}.get(
        platform.machine(), platform.machine()
    )
    suffix = "apple-darwin" if platform.system() == "Darwin" else "unknown-linux-gnu"
    return f"{arch}-{suffix}"


def write_crate(directory, name, files):
    path = directory / f"{name}-{ERYX_VERSION}.crate"
    with tarfile.open(path, "w:gz") as archive:
        for file, content in files.items():
            info = tarfile.TarInfo(f"{name}-{ERYX_VERSION}/{file}")
            info.size = len(content)
            archive.addfile(info, io.BytesIO(content.encode()))
    return path


class BuildSandboxRuntimeTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        self.marker = self.dir / "precompiler-ran"
        self.seen = self.dir / "cargo-saw"

        self.eryx = write_crate(self.dir, "eryx", {"Cargo.toml": "published\n"})
        self.precompiler = write_crate(
            self.dir,
            "eryx-precompile",
            {"Cargo.toml": "published\n", "Cargo.lock": "published\n"},
        )

        self.bin = self.dir / "bin"
        self.bin.mkdir()
        for name, content in (
            ("cargo", FAKE_CARGO),
            ("eryx-precompile", FAKE_PRECOMPILER),
        ):
            (self.bin / name).write_text(content)
            (self.bin / name).chmod(0o755)

        (self.dir / "tzdata").mkdir()
        self.tzdata = self.dir / "tzdata" / "tzdata-1-py3-none-any.whl"
        with zipfile.ZipFile(self.tzdata, "w") as wheel:
            wheel.writestr("tzdata/__init__.py", "")

    def build(self, changed=None):
        pins = self.dir / "pins"
        lines = []
        for path in (self.precompiler, self.eryx, self.tzdata):
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            if path == changed:
                digest = "0" * 64
            lines.append(f"{digest}  {path.as_uri()}\n")
        pins.write_text("".join(lines))
        return subprocess.run(
            [str(SCRIPT), host_triple()],
            env={
                **os.environ,
                "PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}",
                "CARGO_TARGET_DIR": str(self.dir / "target"),
                "FAKE_PRECOMPILER": str(self.bin / "eryx-precompile"),
                "MARKER": str(self.marker),
                "SEEN": str(self.seen),
                "SANDBOX_RUNTIME_PINS": str(pins),
                "SANDBOX_RUNTIME_OUT": str(self.dir / "out"),
            },
            capture_output=True,
            text=True,
        )

    def artifact(self):
        return self.dir / "out" / host_triple() / "runtime.tar.gz"

    def test_packs_a_preinitialised_baseline_runtime(self):
        result = self.build()

        self.assertEqual(result.returncode, 0, result.stderr)
        with tarfile.open(self.artifact()) as archive:
            names = set(archive.getnames())
            stamp = archive.extractfile("wasmtime-version").read().decode()
        self.assertLessEqual(
            {
                "runtime.cwasm",
                "python-stdlib/encodings/__init__.py",
                "site-packages/tzdata/__init__.py",
            },
            names,
        )
        locked = re.search(r'name = "wasmtime"\nversion = "([^"]+)"', LOCK.read_text())
        self.assertEqual(stamp, f"{locked.group(1)}\n")
        arguments = self.marker.read_text()
        self.assertIn("--preinit", arguments)
        self.assertIn("--cpu-features baseline", arguments)

    def test_builds_the_precompiler_locked_against_the_patched_eryx(self):
        result = self.build()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("--locked", (self.seen / "args").read_text().split("\n"))
        self.assertEqual((self.seen / "Cargo.lock").read_bytes(), LOCK.read_bytes())
        self.assertEqual(
            (self.seen / "eryx.toml").read_bytes(), VENDORED_MANIFEST.read_bytes()
        )

    def test_a_changed_checksum_fails_before_anything_is_built(self):
        for changed in (self.precompiler, self.eryx, self.tzdata):
            with self.subTest(changed=changed.name):
                result = self.build(changed=changed)

                self.assertNotEqual(result.returncode, 0)
                self.assertIn("checksum", result.stderr)
                self.assertFalse(self.seen.exists())
                self.assertFalse(self.marker.exists())
                self.assertFalse(self.artifact().exists())

    def test_pins_cover_the_crates_the_precompiler_is_built_from(self):
        pins = PINS.read_text()

        for crate in ("eryx", "eryx-precompile"):
            self.assertIn(
                f"https://static.crates.io/crates/{crate}/{crate}-{ERYX_VERSION}.crate",
                pins,
            )


if __name__ == "__main__":
    unittest.main()
