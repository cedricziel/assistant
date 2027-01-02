#!/usr/bin/env python3
"""Approve a tool call at the CLI's prompt, on a real terminal.

Usage: cli-approval-smoke.py <assistant binary> <HOME>

Stops the instance's orchestrator worker, which shares the bus and could claim
the CLI's turn, and takes the allow rule for the forecast tool away while it
runs, so that the CLI has to ask. Answers once as soon as the question shows,
which must not count, and once when the CLI asks for the answer. A bare "y"
there must be asked again.
"""

import os
import pty
import re
import select
import signal
import sys
import time

binary, home = sys.argv[1:3]
try:
    with open(os.path.join(home, "orchestrator.pid"), encoding="utf-8") as f:
        os.kill(int(f.read()), signal.SIGTERM)
    time.sleep(2)
except ProcessLookupError:
    pass
settings = os.path.join(home, ".assistant/orgs/default/org.toml")
with open(settings, encoding="utf-8") as f:
    allowing = f.read()
with open(settings, "w", encoding="utf-8") as f:
    f.write(allowing.replace('allow = ["mcp__demo__get-forecast"]', "allow = []"))

env = {"PATH": os.environ["PATH"], "HOME": home, "TERM": "xterm", "RUST_LOG": "error"}
pid, fd = pty.fork()
if pid == 0:
    os.execve(binary, [binary], env)

seen = b""


def read_for(seconds, pattern):
    """Read up to `seconds`, and say whether `pattern` showed."""
    global seen
    end = time.time() + seconds
    while time.time() < end:
        found = re.search(pattern, seen)
        if found:
            seen = seen[found.end() :]
            return True
        if select.select([fd], [], [], 0.05)[0]:
            chunk = os.read(fd, 4096)
            # The line editor asks where the cursor is.
            if b"\x1b[6n" in chunk:
                os.write(fd, b"\x1b[1;1R")
            seen += chunk
    return False


def expect(pattern, seconds=60):
    if not read_for(seconds, pattern):
        sys.exit(f"FAIL: never saw {pattern!r}: {seen[-800:]!r}")


try:
    expect(rb"Assistant ready")
    read_for(1, rb"(?!)")
    os.write(fd, b"what is the weather?\r")
    expect(rb"requires confirmation")
    os.write(fd, b"yes\r")
    marker = rb"Type yes to allow, no to refuse: "
    expect(marker)
    if read_for(3, rb"Sunny|It is sunny"):
        sys.exit("FAIL: an answer typed as the question appeared ran the call")
    print("PASS: an answer typed as the question appeared does not count")
    os.write(fd, b"y\r")
    expect(marker)
    print("PASS: a bare y is asked again")
    os.write(fd, b"yes\r")
    expect(rb"[Ss]unny")
    print("PASS: an answer typed when asked runs the call")
finally:
    try:
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    with open(settings, "w", encoding="utf-8") as f:
        f.write(allowing)
