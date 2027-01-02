#!/usr/bin/env python3
"""Check that `run-code` runs on a web turn and on a scheduled turn.

Usage: run-code-smoke.py <URL> <HOME>

The instance must come from `start-instance.sh --mcp-demo`, with a binary that
embeds the sandbox runtime (`make sandbox-runtime` before the build). The
scripted model answers "sum of squares" with a `run-code` call and then repeats
what the tool returned, so the number in the reply comes from the sandbox.

1. Web turn: sends the message over the REST API and reads the conversation.
2. Scheduled turn: creates a one-off task with the `schedule` tool over MCP and
   waits for the scheduler, which checks once a minute.

Prints one PASS/FAIL line per turn and exits non-zero on any failure.
Standard library only.
"""

import datetime
import importlib.util
import json
import pathlib
import sqlite3
import sys
import time
import urllib.request

# Keeps the import below from leaving a __pycache__ in the skill folder.
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "mcp_smoke", pathlib.Path(__file__).with_name("mcp-smoke.py"))
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)

PROMPT = "Compute the sum of squares from 1 to 100"
EXPECTED = str(sum(i * i for i in range(1, 101)))


def request(url, token, body=None):
    headers = {"Authorization": f"Bearer {token}", "Content-Type": "application/json"}
    data = None if body is None else json.dumps(body).encode()
    return urllib.request.urlopen(
        urllib.request.Request(url, data=data, headers=headers), timeout=120)


def wait_for(read, seconds):
    """The first reply containing the number, or the last thing seen."""
    deadline = time.monotonic() + seconds
    while True:
        replies = read()
        found = next((r for r in replies if EXPECTED in r), None)
        if found or time.monotonic() > deadline:
            return found is not None, found or (replies[-1] if replies else "no reply")
        time.sleep(2)


def web_turn(url, home):
    token = smoke.sign_in(url, home, "conversations:read conversations:write")
    with request(f"{url}/api/conversations", token, {}) as resp:
        conversation = json.load(resp)["id"]
    messages = f"{url}/api/conversations/{conversation}/messages"
    # The stream has no end while a separate orchestrator runs the turn.
    request(messages, token, {"message": PROMPT}).close()

    def read():
        with request(f"{url}/api/conversations/{conversation}", token) as resp:
            body = json.load(resp)
        return [m["content"] for m in body["messages"] if m["role"] == "assistant"]

    return wait_for(read, 90)


def scheduled_turn(url, home):
    token = smoke.sign_in(url, home, "mcp:execute", f"{url}/mcp")
    rpc, _ = smoke.mcp_http(url, token)
    prompt = f"{PROMPT} (scheduled)"
    now = datetime.datetime.now(datetime.timezone.utc)
    reply = rpc({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
        "name": "schedule", "arguments": {"operations": [{
            "action": "create", "name": "verify-run-code", "prompt": prompt,
            "run_at": (now + datetime.timedelta(seconds=2)).isoformat()}]}}})["result"]
    if reply.get("isError"):
        return False, json.dumps(reply)[:200]

    def read():
        replies = []
        for db in pathlib.Path(home, ".assistant", "orgs", "default", "spaces").glob("*/space.db"):
            with sqlite3.connect(f"file:{db}?mode=ro", uri=True) as connection:
                # The scheduler puts the time in front of the prompt.
                replies += [row[0] for row in connection.execute(
                    "SELECT content FROM messages WHERE role = 'assistant' AND conversation_id IN"
                    " (SELECT conversation_id FROM messages WHERE content LIKE ?)",
                    (f"%{prompt}",))]
            connection.close()
        return replies

    return wait_for(read, 150)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    url, home = sys.argv[1].rstrip("/"), sys.argv[2]
    if not url or not pathlib.Path(home).name.startswith("assistant-verify."):
        sys.exit(f"refusing: {home!r} is not a start-instance.sh HOME")
    failed = False
    for name, turn in (("web turn", web_turn), ("scheduled turn", scheduled_turn)):
        try:
            ok, detail = turn(url, home)
        except Exception as e:  # noqa: BLE001 - report and continue
            ok, detail = False, repr(e)
        failed |= not ok
        print(f"{'PASS' if ok else 'FAIL'} run-code on a {name}: {' '.join(detail.split())[:160]}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
