"""Cross.toml settings the release builds depend on."""

import tomllib
import unittest
from pathlib import Path

CROSS = Path(__file__).resolve().parent.parent / "Cross.toml"


class CrossConfigTest(unittest.TestCase):
    def test_the_container_sees_the_sandbox_requirement(self):
        # Without it a musl release builds without the runtime and still passes.
        config = tomllib.loads(CROSS.read_text())

        self.assertIn(
            "ASSISTANT_REQUIRE_SANDBOX",
            config.get("build", {}).get("env", {}).get("passthrough", []),
        )


if __name__ == "__main__":
    unittest.main()
