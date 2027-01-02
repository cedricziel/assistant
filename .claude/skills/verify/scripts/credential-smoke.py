#!/usr/bin/env python3
"""Check what each credential may do on an instance from start-instance.sh --mcp-demo.

Usage: credential-smoke.py <URL> <HOME>

Creates a member of the `default` space who is no org admin, then checks that
the member can post a message and that an MCP token is refused by the REST API.

Prints one PASS/FAIL line per check and exits non-zero on any failure.
Standard library only.
"""

import importlib.util
import json
import pathlib
import secrets
import sys
import urllib.error
import urllib.request

sys.dont_write_bytecode = True
_spec = importlib.util.spec_from_file_location(
    "mcp_smoke", pathlib.Path(__file__).with_name("mcp-smoke.py"))
smoke = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(smoke)


def call(url, token, method, path, body=None):
    """Status and decoded JSON (or text) of one REST call."""
    req = urllib.request.Request(
        f"{url}{path}", method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=90) as resp:
            status, text = resp.status, resp.read().decode()
    except urllib.error.HTTPError as e:
        status, text = e.code, e.read().decode()
    try:
        return status, json.loads(text)
    except ValueError:
        return status, text


def add_member(url, admin):
    """A new member of the `default` space, and what they sign in with."""
    _, orgs = call(url, admin, "GET", "/api/orgs")
    org = next(o["id"] for o in orgs if o["slug"] == "default")
    _, spaces = call(url, admin, "GET", f"/api/orgs/{org}/spaces")
    space = next(s["id"] for s in spaces if s["slug"] == "default")
    account = {"email": "member@localhost", "password": secrets.token_urlsafe(18)}
    status, user = call(url, admin, "POST", f"/api/orgs/{org}/users",
                        {**account, "name": "Member"})
    if status != 201:
        raise RuntimeError(f"create user {status}: {user}")
    status, body = call(url, admin, "POST", f"/api/orgs/{org}/spaces/{space}/members",
                        {"user_id": user["id"], "role": "member"})
    if status not in (200, 201):
        raise RuntimeError(f"add member {status}: {body}")
    return account


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: credential-smoke.py <URL> <HOME>")
    url, home = sys.argv[1].rstrip("/"), sys.argv[2]
    report = smoke.report

    admin = smoke.sign_in(url, home, "openid")
    account = add_member(url, admin)
    member = smoke.sign_in(url, home, "openid", account=account)

    status, body = call(url, member, "POST", "/api/quick-message", {"message": "hello"})
    report("member posts a message", status == 201, f"{status} {str(body)[:100]}")

    mcp = smoke.sign_in(url, home, "mcp:execute", f"{url}/mcp", account=account)
    status, _ = call(url, mcp, "GET", "/api/conversations")
    report("MCP token is refused by the REST API", status == 401, str(status))

    sys.exit(1 if smoke.failed else 0)


if __name__ == "__main__":
    main()
