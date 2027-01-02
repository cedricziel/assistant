"""third_party/eryx differs from the published crate only as its README says.

Downloads the published crate named in sandbox-runtime.pins and compares.
"""

import hashlib
import io
import re
import subprocess
import tarfile
import tempfile
import unittest
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VENDOR = ROOT / "third_party" / "eryx"
PINS = ROOT / "scripts" / "sandbox-runtime.pins"
# Every change to the crate's code.
PATCH = ROOT / "third_party" / "eryx-memory-refusals.patch"
VERSION = re.search(
    r'^eryx = \{ version = "=([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M
).group(1)

# Published files the library build never reads. The precompiler's build takes
# them from the published crate.
LEFT_OUT = (
    ".cargo_vcs_info.json",
    "Cargo.lock",
    "Cargo.toml.orig",
    "benches/",
    "examples/",
    "python-stdlib.tar.zst",
    "tests/",
)
# The crate is published without its licence texts. These are the ones at the
# root of the upstream repository at the release tag.
ADDED = {
    "LICENSE-APACHE": "22ab1c882648692fc433ab141084eca4f6d85f91de01ab0958aa9e1141fee011",
    "LICENSE-MIT": "58551d8f9f6eaf6ffa4ec1865d6bbe259eeca8a6290d4eea7a20a1b23c93fae1",
}
# `wasmtime*` requirements, and what each becomes.
REQUIREMENTS = {'"51.0.0"': '"51.0.2"', '"=51.0.0"': '"=51.0.2"'}


def published():
    """The files of the published crate, checked against the pinned checksum."""
    expected, url = next(
        line.split()
        for line in PINS.read_text().splitlines()
        if line.endswith(f"/eryx-{VERSION}.crate")
    )
    request = urllib.request.Request(url, headers={"User-Agent": "vendor-check"})
    with urllib.request.urlopen(request, timeout=120) as response:
        crate = response.read()
    assert hashlib.sha256(crate).hexdigest() == expected, f"checksum of {url}"
    with tarfile.open(fileobj=io.BytesIO(crate)) as archive:
        return {
            member.name.split("/", 1)[1]: archive.extractfile(member).read()
            for member in archive.getmembers()
            if member.isfile()
        }


def bump_wasmtime(manifest):
    """The published manifest with only the `wasmtime*` requirements raised."""
    section = ""
    lines = []
    for line in manifest.splitlines(keepends=True):
        if line.startswith("["):
            section = line
        name, separator, requirement = line.partition(" = ")
        if (
            re.match(r"\[(dev-)?dependencies\.wasmtime[a-z-]*\]", section)
            and name == "version"
            and separator
        ):
            line = f"version = {REQUIREMENTS[requirement.strip()]}\n"
        lines.append(line)
    return "".join(lines)


def patched(files):
    """`files` with the patch applied to the ones it names."""
    names = re.findall(r"^\+\+\+ b/(\S+)", PATCH.read_text(), re.M)
    with tempfile.TemporaryDirectory() as folder:
        for name in names:
            path = Path(folder, name)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(files[name])
        subprocess.run(
            ["patch", "-p1", "-s", "-F0", "-i", PATCH],
            cwd=folder,
            check=True,
        )
        return files | {name: Path(folder, name).read_bytes() for name in names}


class VendoredEryxTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.published = published()
        cls.vendored = {
            path.relative_to(VENDOR).as_posix(): path.read_bytes()
            for path in VENDOR.rglob("*")
            if path.is_file()
        }

    def test_holds_every_published_file_the_build_can_read(self):
        kept = {name for name in self.published if not name.startswith(LEFT_OUT)}

        self.assertEqual(set(self.vendored), kept | set(ADDED))

    def test_only_the_patch_the_wasmtime_requirements_and_the_readme_differ(self):
        expected = patched(self.published)
        for name, content in self.vendored.items():
            if name in ("Cargo.toml", "README.md") or name in ADDED:
                continue
            with self.subTest(name):
                self.assertTrue(content == expected[name], f"{name} differs")

        manifest = self.published["Cargo.toml"].decode()
        self.assertEqual(
            self.vendored["Cargo.toml"].decode(), bump_wasmtime(manifest)
        )
        self.assertNotEqual(bump_wasmtime(manifest), manifest)

    def test_the_licence_texts_are_upstreams(self):
        for name, digest in ADDED.items():
            with self.subTest(name):
                self.assertEqual(
                    hashlib.sha256(self.vendored[name]).hexdigest(), digest
                )


if __name__ == "__main__":
    unittest.main()
