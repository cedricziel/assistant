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

FAKE_PRECOMPILER = """#!/bin/sh
echo "$@" > "$MARKER"
while [ $# -gt 0 ]; do [ "$1" = -o ] && out=$2; shift; done
mkdir -p "$XDG_CACHE_HOME/eryx/python-stdlib-fake/encodings"
echo stdlib > "$XDG_CACHE_HOME/eryx/python-stdlib-fake/encodings/__init__.py"
echo native > "$out"
"""


def host_triple():
    arch = {"arm64": "aarch64", "AMD64": "x86_64"}.get(
        platform.machine(), platform.machine()
    )
    suffix = "apple-darwin" if platform.system() == "Darwin" else "unknown-linux-gnu"
    return f"{arch}-{suffix}"


class BuildSandboxRuntimeTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        self.marker = self.dir / "precompiler-ran"

        name = f"eryx-precompile-{host_triple()}"
        release = self.dir / f"eryx-precompile-v{ERYX_VERSION}"
        release.mkdir()
        self.precompiler = release / f"{name}.tar.xz"
        with tarfile.open(self.precompiler, "w:xz") as archive:
            info = tarfile.TarInfo(f"{name}/eryx-precompile")
            info.mode = 0o755
            info.size = len(FAKE_PRECOMPILER)
            archive.addfile(info, io.BytesIO(FAKE_PRECOMPILER.encode()))

        (self.dir / "tzdata").mkdir()
        self.tzdata = self.dir / "tzdata" / "tzdata-1-py3-none-any.whl"
        with zipfile.ZipFile(self.tzdata, "w") as wheel:
            wheel.writestr("tzdata/__init__.py", "")

    def build(self, changed=None):
        pins = self.dir / "pins"
        lines = []
        for path in (self.precompiler, self.tzdata):
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            if path == changed:
                digest = "0" * 64
            lines.append(f"{digest}  {path.as_uri()}\n")
        pins.write_text("".join(lines))
        return subprocess.run(
            [str(SCRIPT), host_triple()],
            env={
                **os.environ,
                "MARKER": str(self.marker),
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
        self.assertLessEqual(
            {
                "runtime.cwasm",
                "python-stdlib/encodings/__init__.py",
                "site-packages/tzdata/__init__.py",
            },
            names,
        )
        arguments = self.marker.read_text()
        self.assertIn("--preinit", arguments)
        self.assertIn("--cpu-features baseline", arguments)

    def test_a_changed_checksum_fails_before_the_precompiler_runs(self):
        for changed in (self.precompiler, self.tzdata):
            with self.subTest(changed=changed.name):
                result = self.build(changed=changed)

                self.assertNotEqual(result.returncode, 0)
                self.assertIn("checksum", result.stderr)
                self.assertFalse(self.marker.exists())
                self.assertFalse(self.artifact().exists())

    def test_pins_cover_every_release_host(self):
        pins = PINS.read_text()

        for host in (
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
            "aarch64-apple-darwin",
        ):
            self.assertIn(
                f"/eryx-precompile-v{ERYX_VERSION}/eryx-precompile-{host}.tar.xz", pins
            )


if __name__ == "__main__":
    unittest.main()
