#!/usr/bin/env python3
"""Check what each credential may do on an instance from start-instance.sh --mcp-demo.

Usage: credential-smoke.py <URL> <HOME>

Creates a member of the `default` space who is no org admin, then checks that
the member can post a message, that an MCP token is refused by the REST API,
that a session cookie made from an API key keeps the key's role, and that an
API key can be created, listed, used and revoked.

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


def call(url, token, method, path, body=None, cookie=None):
    """Status and decoded JSON (or text) of one REST call, with a bearer
    `token` or else a session `cookie`."""
    credential = {"Cookie": cookie, "Origin": url} if cookie else {"Authorization": f"Bearer {token}"}
    req = urllib.request.Request(
        f"{url}{path}", method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={**credential, "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=90) as resp:
            status, text = resp.status, resp.read().decode()
    except urllib.error.HTTPError as e:
        status, text = e.code, e.read().decode()
    try:
        return status, json.loads(text)
    except ValueError:
        return status, text


def session_cookie(url, token):
    """The cookie `/login` gives for `token`."""
    _, headers, _ = smoke.post(f"{url}/login", {"token": token}, {"Origin": url}, form=True)
    cookie = next((v for k, v in headers.items() if k.lower() == "set-cookie"), "")
    return cookie.split(";")[0]


def add_member(url, admin):
    """A new member of the `default` space, what they sign in with, and the
    path of their membership."""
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
    return account, f"/api/orgs/{org}/spaces/{space}/members/{user['id']}"


def create_key(url, token):
    status, key = call(url, token, "POST", "/api/users/me/api-keys",
                       {"name": "verify", "scopes": ["conversations:write"]})
    if status != 201:
        raise RuntimeError(f"create key {status}: {key}")
    return key


def check_keys(url, admin, member, membership):
    report = smoke.report
    hello = {"message": "hello"}

    call(url, admin, "PATCH", membership, {"role": "viewer"})
    key = create_key(url, member)
    call(url, admin, "PATCH", membership, {"role": "member"})
    cookie = session_cookie(url, key["plaintext"])
    status, body = call(url, None, "POST", "/api/quick-message", hello, cookie=cookie)
    report("session keeps the viewer role of its key", status == 403, f"{status} {str(body)[:100]}")

    key = create_key(url, member)
    _, listed = call(url, member, "GET", "/api/users/me/api-keys")
    report("API key is listed", any(k["id"] == key["id"] for k in listed), f"{len(listed)} keys")
    status, body = call(url, key["plaintext"], "POST", "/api/quick-message", hello)
    report("API key posts a message", status == 201, f"{status} {str(body)[:100]}")
    status, _ = call(url, member, "DELETE", f"/api/users/me/api-keys/{key['id']}")
    after, _ = call(url, key["plaintext"], "GET", "/api/conversations")
    report("revoked API key is refused", status == 204 and after == 401, f"{status}, then {after}")


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: credential-smoke.py <URL> <HOME>")
    url, home = sys.argv[1].rstrip("/"), sys.argv[2]
    report = smoke.report

    admin = smoke.sign_in(url, home, "openid")
    account, membership = add_member(url, admin)
    member = smoke.sign_in(url, home, "openid", account=account)

    status, body = call(url, member, "POST", "/api/quick-message", {"message": "hello"})
    report("member posts a message", status == 201, f"{status} {str(body)[:100]}")

    mcp = smoke.sign_in(url, home, "mcp:execute", f"{url}/mcp", account=account)
    status, _ = call(url, mcp, "GET", "/api/conversations")
    report("MCP token is refused by the REST API", status == 401, str(status))

    check_keys(url, admin, member, membership)

    sys.exit(1 if smoke.failed else 0)


if __name__ == "__main__":
    main()
