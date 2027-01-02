#!/usr/bin/env python3
"""Check that Stop reaches a turn the orchestrator process runs.

Usage: stop-smoke.py <URL> <HOME>   (instance from start-instance.sh --mcp-demo)

Signs in as the seeded admin, sends "Hold this turn" (the scripted model does
not answer it for a minute), cancels it on the web server and checks that the
orchestrator process dropped it. A first cancel, sent while the space database
refuses to record cancels, must answer 503 and leave the turn held.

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
import urllib.error
import urllib.request

# mcp-smoke.py has the sign-in and report helpers; its name is not importable.
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "mcp_smoke", pathlib.Path(__file__).with_name("mcp-smoke.py"))
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)


def api(url, token, path, body=None):
    request = urllib.request.Request(
        f"{url}/api{path}", data=None if body is None else json.dumps(body).encode(),
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"})
    return urllib.request.urlopen(request, timeout=90)


def status_while_refused(home, send):
    """The HTTP status `send` gets while the space cannot record a cancel."""
    database = pathlib.Path(home, ".assistant/orgs/default/spaces/default/space.db")
    space = sqlite3.connect(database, timeout=10, isolation_level=None)
    space.execute("CREATE TRIGGER refuse_stops BEFORE INSERT ON turn_cancellations "
                  "WHEN NEW.cancelled = 1 BEGIN SELECT RAISE(ABORT, 'injected'); END")
    try:
        with send() as response:
            return response.status
    except urllib.error.HTTPError as error:
        return error.code
    finally:
        space.execute("DROP TRIGGER refuse_stops")
        space.close()


def wait_for(condition, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if condition():
            return True
        time.sleep(0.1)
    return False


def main():
    url, home = sys.argv[1], sys.argv[2]
    log = pathlib.Path(home, "orchestrator.log")
    token = smoke.sign_in(url, home, "conversations:read conversations:write")
    with api(url, token, "/conversations", {"title": "stop"}) as response:
        conversation = json.load(response)["id"]

    stream = api(url, token, f"/conversations/{conversation}/messages",
                 {"message": "Hold this turn"})
    run = stream.headers["X-Run-Id"]
    frames = []
    reader = threading.Thread(
        target=lambda: frames.extend(line.decode() for line in stream), daemon=True)
    reader.start()

    # Long enough for the orchestrator to claim it and call the model.
    time.sleep(3)
    held = reader.is_alive() and "Turn completed via worker" not in log.read_text()
    smoke.report("the turn is held", held)

    def cancel():
        return api(url, token, f"/conversations/{conversation}/turns/{run}/cancel", {})

    status = status_while_refused(home, cancel)
    smoke.report("a stop that cannot be recorded answers 503",
                 status == 503 and reader.is_alive(), str(status))

    cancel().close()
    dropped = wait_for(lambda: "Turn cancelled; discarding result" in log.read_text(), 5)
    smoke.report("the orchestrator dropped the turn", dropped)

    reader.join(10)
    text = "".join(frames)
    smoke.report(
        "the stream ends as a cancelled turn that had started",
        '"reason":"cancelled"' in text and "user_message_persisted" not in text,
        "" if not reader.is_alive() else "stream still open")

    status_path = f"/conversations/{conversation}/turns/{run}/status"
    with api(url, token, status_path) as response:
        state = json.load(response)["state"]
    smoke.report("the turn status is errored", state == "errored", state)
    sys.exit(1 if smoke.failed else 0)


if __name__ == "__main__":
    main()
