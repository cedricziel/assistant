"""check-server-binary.sh: what stops a release from shipping a broken sandbox."""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "check-server-binary.sh"
WORKFLOWS = ROOT / ".github" / "workflows"
COMPILES_A_RELEASE_SERVER = re.compile(
    r"(cargo|cross) build --release.*-p assistant-cli|make build-macos-binary"
)


class CheckServerBinaryTest(unittest.TestCase):
    def check(self, body):
        """Run the script on a stand-in binary made of the shell lines `body`."""
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder, "assistant")
            binary.write_text(f"#!/bin/sh\n{body}\n")
            binary.chmod(0o755)
            return subprocess.run(
                [SCRIPT, binary],
                capture_output=True,
                text=True,
                env={**os.environ, "SECRET_MARK": "leaked"},
            )

    def test_a_binary_that_passes_the_sandbox_check_passes(self):
        result = self.check('[ "$*" = "sandbox check" ] && echo "sandbox ok"')

        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_binary_without_the_runtime_fails_and_says_why(self):
        result = self.check(
            'echo "Error: this build has no sandbox runtime" >&2; exit 1'
        )

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("this build has no sandbox runtime", result.stderr)

    def test_success_without_the_answer_fails(self):
        result = self.check("exit 0")

        self.assertNotEqual(result.returncode, 0)

    def test_the_binary_gets_an_empty_home_and_environment(self):
        result = self.check(
            '[ -z "$(ls -A "$HOME")" ] && [ -z "$SECRET_MARK" ] && echo "sandbox ok"'
        )

        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_missing_binary_fails(self):
        result = subprocess.run([SCRIPT, "/nonexistent/assistant"], capture_output=True)

        self.assertNotEqual(result.returncode, 0)


class ReleasePathsTest(unittest.TestCase):
    def test_every_workflow_that_compiles_a_release_server_checks_it(self):
        compiling = [
            workflow
            for workflow in sorted(WORKFLOWS.glob("*.yml"))
            if COMPILES_A_RELEASE_SERVER.search(workflow.read_text())
        ]

        self.assertTrue(compiling, "no workflow compiles the server")
        for workflow in compiling:
            with self.subTest(workflow=workflow.name):
                self.assertIn("check-server-binary.sh", workflow.read_text())


if __name__ == "__main__":
    unittest.main()
