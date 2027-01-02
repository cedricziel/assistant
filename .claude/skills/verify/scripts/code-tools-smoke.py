#!/usr/bin/env python3
"""Check that a script's tool calls work on a web turn.

Usage: code-tools-smoke.py <URL> <HOME>

The instance must come from `start-instance.sh --mcp-demo`, with a binary that
embeds the sandbox runtime. The scripted model answers "compare the forecasts"
with a `run-code` call whose script calls the demo's forecast tool twice and
then `bash`, which needs approval.

Approves the `bash` call over the REST API, then checks that the reply has what
the script printed and that nothing stored for the conversation has what it did
not print.

Prints one PASS/FAIL line per check and exits non-zero on any failure.
Standard library only.
"""

import importlib.util
import json
import pathlib
import sqlite3
import sys
import threading
import time
import urllib.request

# Keeps the import below from leaving a __pycache__ in the skill folder.
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "mcp_smoke", pathlib.Path(__file__).with_name("mcp-smoke.py"))
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)

PROMPT = "Please compare the forecasts"
PRINTED = ("warmest: Berlin", "noted")
# The summaries of the two forecasts. The script prints neither.
UNPRINTED = ("light breeze", "Light rain")


def wait_for(what, probe, seconds=90):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = probe()
        if value:
            return value
        time.sleep(1)
    sys.exit(f"FAIL timed out waiting for {what}")


def stored_rows(home, conversation):
    """The conversation's rows of every table of every space database. Tables
    that name no conversation are read whole, bar the skill index, which has
    this skill's own text."""
    for db in pathlib.Path(home, ".assistant", "orgs", "default", "spaces").glob("*/space.db"):
        connection = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        tables = connection.execute("SELECT name FROM sqlite_master WHERE type = 'table'")
        for (table,) in tables.fetchall():
            if table == "skills":
                continue
            query, values = f'SELECT * FROM "{table}"', ()
            try:
                columns = [c[1] for c in connection.execute(f'PRAGMA table_info("{table}")')]
                if "conversation_id" in columns:
                    query, values = f"{query} WHERE conversation_id = ?", (conversation,)
                for row in connection.execute(query, values):
                    yield table, repr(row)
            except sqlite3.OperationalError:
                continue  # a virtual table this Python cannot read
        connection.close()


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    url, home = sys.argv[1].rstrip("/"), sys.argv[2]
    if not url or not pathlib.Path(home).name.startswith("assistant-verify."):
        sys.exit(f"refusing: {home!r} is not a start-instance.sh HOME")

    token = smoke.sign_in(url, home, "conversations:read conversations:write")
    headers = {"Authorization": f"Bearer {token}", "Content-Type": "application/json"}

    def request(path, body=None):
        data = None if body is None else json.dumps(body).encode()
        return urllib.request.urlopen(
            urllib.request.Request(url + path, data=data, headers=headers), timeout=150)

    def get(path):
        with request(path) as resp:
            return json.load(resp)

    with request("/api/conversations", {}) as resp:
        conversation_id = json.load(resp)["id"]
    conversation = f"/api/conversations/{conversation_id}"
    stream = []

    def send():
        # Has no end while a separate orchestrator runs the turn.
        with request(f"{conversation}/messages", {"message": PROMPT}) as resp:
            for line in resp:
                stream.append(line.decode().rstrip())

    threading.Thread(target=send, daemon=True).start()

    def asked():
        listed = get(f"{conversation}/interactions")
        return listed if isinstance(listed, list) else listed.get("interactions", [])

    def run_id():
        for line in list(stream):
            if line.startswith("data: ") and "run_id" in line:
                return json.loads(line[6:])["run_id"]

    approval = wait_for("an approval", asked)[0]
    run = wait_for("the run id", run_id)
    with request(
        f"{conversation}/turns/{run}/interactions/{approval['interaction_id']}/respond",
        {"kind": "tool_approval", "decision": "allow_once"},
    ) as resp:
        resp.read()

    def reply():
        messages = get(conversation)["messages"]
        return next((m["content"] for m in messages
                     if m["role"] == "assistant" and "warmest" in m["content"]), None)

    said = wait_for("the reply", reply)
    rows = list(stored_rows(home, conversation_id))

    checks = [
        ("the script called both forecasts and, once approved, bash",
         all(text in said for text in PRINTED), " ".join(said.split())[:200]),
        ("the printed lines are stored",
         any(PRINTED[0] in row for _, row in rows), f"{len(rows)} rows read"),
        ("nothing stored for the conversation has an unprinted result",
         not any(text in row for _, row in rows for text in UNPRINTED),
         ", ".join(sorted({table for table, row in rows
                           if any(text in row for text in UNPRINTED)})) or "none"),
    ]
    for name, ok, detail in checks:
        print(f"{'PASS' if ok else 'FAIL'} {name}: {detail}")
    sys.exit(0 if all(ok for _, ok, _ in checks) else 1)


if __name__ == "__main__":
    main()
