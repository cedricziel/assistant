"""build-sandbox-runtime.sh, run against a fake precompiler served from files."""

import hashlib
import io
import os
import platform
import re
import shutil
import subprocess
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "build-sandbox-runtime.sh"
PINS = ROOT / "scripts" / "sandbox-runtime.pins"
SHELL_PINS = ROOT / "scripts" / "sandbox-shell.pins"
COMMANDS = ("coreutils", "awk", "sed", "find", "diffutils", "jq")
RUNTIME_LICENCES = ("runtime-python.notices.md", "LICENSE-APACHE", "LICENSE-MIT")
SHELL_INPUTS = tuple(
    f"{name}{suffix}"
    for name in ("shell", *COMMANDS)
    for suffix in (".wasm", ".notices.md")
)
ERYX_VERSION = re.search(
    r'^eryx = \{ version = "=([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M
).group(1)
LOCK = ROOT / "third_party" / "eryx-precompile" / "Cargo.lock"
VENDORED_MANIFEST = ROOT / "third_party" / "eryx" / "Cargo.toml"

FAKE_PRECOMPILER = """#!/bin/sh
echo "$@" >> "$MARKER"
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

# Serves ghcr.io from files, and passes everything else to the real curl.
FAKE_CURL = """#!/usr/bin/env python3
import os, shutil, sys

args = sys.argv[1:]
url = next(a for a in args if "://" in a)
if not url.startswith("https://ghcr.io/"):
    os.execv(os.environ["REAL_CURL"], ["curl", *args])
with open(os.environ["GHCR_LOG"], "a") as log:
    log.write(" ".join(args) + "\\n")
if url.startswith("https://ghcr.io/token?"):
    print('{"token":"anonymous-token"}')
else:
    blob = url.rsplit(":", 1)[1]
    shutil.copy(os.path.join(os.environ["GHCR_BLOBS"], blob), args[args.index("-o") + 1])
"""


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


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

        self.inputs = self.dir / "shell-inputs"
        self.inputs.mkdir()
        for name in SHELL_INPUTS:
            (self.inputs / name).write_text(f"contents of {name}\n")

        (self.dir / "tzdata").mkdir()
        self.tzdata = self.dir / "tzdata" / "tzdata-1-py3-none-any.whl"
        with zipfile.ZipFile(self.tzdata, "w") as wheel:
            wheel.writestr("tzdata/__init__.py", "")
            wheel.writestr("tzdata-1.dist-info/licenses/LICENSE", "tzdata terms\n")
            wheel.writestr(
                "tzdata-1.dist-info/licenses/licenses/LICENSE_APACHE",
                "tzdata apache terms\n",
            )
        self.licences = []
        release = self.dir / f"eryx-v{ERYX_VERSION}"
        release.mkdir()
        for name in RUNTIME_LICENCES:
            path = release / name
            path.write_text(f"contents of {name}\n")
            self.licences.append(path)

    def build(self, changed=None, shell_urls=None, env=None):
        shell_pins = self.dir / "shell-pins"
        lines = ["# a comment\n", "\n"]
        for name in SHELL_INPUTS:
            path = self.inputs / name
            digest = "0" * 64 if path == changed else sha256(path)
            url = (shell_urls or {}).get(name, path.as_uri())
            lines.append(f"{digest}  {url}  {name}\n")
        shell_pins.write_text("".join(lines))
        pins = self.dir / "pins"
        lines = []
        for path in (self.precompiler, self.eryx, self.tzdata, *self.licences):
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
                "SANDBOX_SHELL_PINS": str(shell_pins),
                **(env or {}),
            },
            capture_output=True,
            text=True,
        )

    def artifact(self, name="runtime"):
        return self.dir / "out" / host_triple() / f"{name}.tar.zst"

    def unpacked(self, name="runtime"):
        tar = subprocess.run(
            ["zstd", "-dcq", str(self.artifact(name))], check=True, capture_output=True
        )
        return tarfile.open(fileobj=io.BytesIO(tar.stdout))

    def test_packs_a_preinitialised_baseline_runtime(self):
        result = self.build()

        self.assertEqual(result.returncode, 0, result.stderr)
        with self.unpacked() as archive:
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
        arguments = self.marker.read_text().split("\n")[0]
        self.assertIn("--preinit", arguments)
        self.assertIn("--cpu-features baseline", arguments)

    def test_the_runtime_carries_the_notices_of_what_it_is_made_of(self):
        result = self.build()

        self.assertEqual(result.returncode, 0, result.stderr)
        with self.unpacked() as archive:
            notices = archive.extractfile("THIRD-PARTY-NOTICES.md").read().decode()
        for text in (
            *(f"contents of {name}" for name in RUNTIME_LICENCES),
            "tzdata terms",
            "tzdata apache terms",
        ):
            self.assertIn(text, notices)

    def test_packs_the_shell_with_its_commands_and_their_notices(self):
        result = self.build()

        self.assertEqual(result.returncode, 0, result.stderr)
        with self.unpacked("shell") as archive:
            names = set(archive.getnames()) - {"commands"}
            notices = archive.extractfile("THIRD-PARTY-NOTICES.md").read().decode()
            stamp = archive.extractfile("wasmtime-version").read()
        self.assertEqual(
            names,
            {
                "shell.cwasm",
                "THIRD-PARTY-NOTICES.md",
                "wasmtime-version",
                *(f"commands/{name}.cwasm" for name in COMMANDS),
            },
        )
        for name in ("shell", *COMMANDS):
            self.assertIn(f"contents of {name}.notices.md", notices)
        with self.unpacked() as archive:
            self.assertEqual(stamp, archive.extractfile("wasmtime-version").read())

    def test_compiles_the_shell_and_its_commands_for_a_baseline_cpu(self):
        result = self.build()

        self.assertEqual(result.returncode, 0, result.stderr)
        compiled = {
            Path(line.split()[1]).name: line
            for line in self.marker.read_text().splitlines()[1:]
        }
        self.assertEqual(
            set(compiled), {f"{name}.wasm" for name in ("shell", *COMMANDS)}
        )
        for name, arguments in compiled.items():
            self.assertIn("--cpu-features baseline", arguments)
            # A command stamped with a language does not load as a command.
            self.assertEqual("--language shell" in arguments, name == "shell.wasm")

    def test_a_ghcr_blob_is_fetched_with_an_anonymous_token(self):
        blob = self.inputs / "jq.wasm"
        blobs = self.dir / "blobs"
        blobs.mkdir()
        (blobs / sha256(blob)).write_bytes(blob.read_bytes())
        curl = self.bin / "curl"
        curl.write_text(FAKE_CURL)
        curl.chmod(0o755)
        log = self.dir / "ghcr.log"

        result = self.build(
            shell_urls={
                "jq.wasm": f"https://ghcr.io/v2/some/repo/blobs/sha256:{sha256(blob)}"
            },
            env={
                "REAL_CURL": shutil.which("curl"),
                "GHCR_LOG": str(log),
                "GHCR_BLOBS": str(blobs),
            },
        )

        self.assertEqual(result.returncode, 0, result.stderr)
        token, download = log.read_text().splitlines()
        self.assertIn("https://ghcr.io/token?scope=repository:some/repo:pull", token)
        self.assertIn("Authorization: Bearer anonymous-token", download)

    def test_a_changed_shell_digest_fails_before_anything_is_built(self):
        for name in SHELL_INPUTS:
            with self.subTest(changed=name):
                result = self.build(changed=self.inputs / name)

                self.assertNotEqual(result.returncode, 0)
                self.assertIn("checksum", result.stderr)
                self.assertFalse(self.seen.exists())
                self.assertFalse(self.artifact("shell").exists())

    def test_the_shell_pins_name_every_input(self):
        pins = [
            line.split()
            for line in SHELL_PINS.read_text().splitlines()
            if line and not line.startswith("#")
        ]

        self.assertEqual(sorted(name for _, _, name in pins), sorted(SHELL_INPUTS))
        for digest, url, name in pins:
            self.assertRegex(digest, r"^[0-9a-f]{64}$", name)
            if url.startswith("https://ghcr.io/"):
                self.assertTrue(url.endswith(f"/blobs/sha256:{digest}"), name)
            else:
                self.assertTrue(url.startswith("https://github.com/"), name)

    def test_builds_the_precompiler_locked_against_the_patched_eryx(self):
        result = self.build()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("--locked", (self.seen / "args").read_text().split("\n"))
        self.assertEqual((self.seen / "Cargo.lock").read_bytes(), LOCK.read_bytes())
        self.assertEqual(
            (self.seen / "eryx.toml").read_bytes(), VENDORED_MANIFEST.read_bytes()
        )

    def test_a_changed_checksum_fails_before_anything_is_built(self):
        for changed in (self.precompiler, self.eryx, self.tzdata, *self.licences):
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
        for name in RUNTIME_LICENCES:
            self.assertRegex(
                pins, rf"https://\S+/eryx-v{re.escape(ERYX_VERSION)}/{re.escape(name)}\n"
            )


if __name__ == "__main__":
    unittest.main()
