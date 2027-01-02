---
name: verify
description: >
  Run a throwaway assistant server with the freshly built web app and drive it
  in a browser or with MCP clients to confirm a change works end to end. Use
  before opening a PR that changes user-visible behavior (web UI, sign-in,
  OAuth, routing, the MCP server or MCP Apps), or when asked to verify,
  smoke-test or "see it working".
---

# Verify

Starts an isolated server (temporary `HOME`, free loopback ports, no user
config, a generated admin password) and checks behavior in the preview browser
or with MCP clients. Never point this at `~/.assistant` or a live server.

## 1. Build

```sh
make build-web                 # app/build/web, embedded by the server
cargo build -p assistant-cli   # target/debug/assistant
```

Rebuild the web app after every Flutter change; `cargo build` alone embeds the
previous web build.

To check `run-code`, run `make sandbox-runtime` before `cargo build`. Without
it the server has no such tool.

For the MCP flows, also build the example MCP server once:

```sh
(cd examples/mcp-apps-demo && npm ci && npm run build)
```

## 2. Start an instance

```sh
.claude/skills/verify/scripts/start-instance.sh              # web UI + orchestrator
.claude/skills/verify/scripts/start-instance.sh --mcp-demo   # plus the MCP demo
```

It prints `URL`, `HOME`, `PID`, `LOG` and `ADMIN_CREDENTIALS`. On first start
the server seeds org `default` with user `admin@localhost` and writes the
generated password to `ADMIN_CREDENTIALS` (`password: …` line). The web UI
only publishes turns, so the script also starts `orchestrator run --no-repl`
on the same `HOME` (log: `HOME/orchestrator.log`).

`--mcp-demo` lists `examples/mcp-apps-demo` under `[mcp]` and points the org's
LLM at the scripted model in `crates/web-ui/e2e/tests/support/mock-ollama.mjs`:
any message containing "weather" calls `mcp__demo__get-forecast`, one
containing "events surface" calls `render-surface` with a link outside the
allowlist, and one containing "sum of squares" or "compare the forecasts" calls
`run-code`. The mode also
allows the forecast tool in `[permissions]`, since web and MCP turns cannot
prompt.

## 3. Drive it

Use the preview tools in an **incognito** tab (`profileId: "incognito"`,
`reuseExistingTab: false`) so no session leaks between runs.

- Open `URL/login` directly and refresh. Both loads should show Flutter's
  Assistant sign-in screen with the current host and a **Sign in** button.
  Check that refreshing `/login?reason=session-ended` preserves the banner.
- With a single OIDC organization and a test IdP, **Sign in** should open
  the IdP directly. With multiple organizations, expect the email step first.
- Flutter renders to a canvas: the accessibility tree is mostly empty, so
  click by coordinates from a screenshot. Server-rendered pages
  (`/oauth/authorize`) have normal refs.
- Wait on URLs with `preview_wait_for` (`urlIncludes`) rather than sleeping.

## 4. Check the MCP server

With an instance started with `--mcp-demo`:

```sh
.claude/skills/verify/scripts/mcp-smoke.py <URL> <HOME>
```

It prints a `PASS`/`FAIL` line per check and exits non-zero on a failure:

- `assistant mcp` over stdio with the instance's `HOME` lists its tools;
- a client registered at `/oauth/register` signs in as the admin with PKCE and
  `resource=<URL>/mcp`, then lists tools on `/mcp` and calls
  `mcp__demo__get-forecast`. Pass another tool and JSON arguments as the third
  and fourth arguments.
- a client declaring the Tasks extension calls `run-prompt`, gets a `working`
  task and polls `tasks/get` until it is `completed`; a second `run-prompt`
  saying "Hold this turn", which the scripted model never answers in time, is
  cancelled with `tasks/cancel` and settles as `cancelled`.

## 5. Check code execution

With an instance started with `--mcp-demo` from a binary that embeds the
sandbox runtime:

```sh
.claude/skills/verify/scripts/run-code-smoke.py <URL> <HOME>
```

It sends a web turn over the REST API and creates a one-off scheduled task over
MCP. The scripted model calls `run-code` on both and repeats what it returned.
Expect two `PASS` lines with `338350`. The scheduled one takes up to a minute,
the scheduler's check interval. Then check that `assistant sandbox check` of the
same binary prints `sandbox ok`.

To check the tools a script calls, run on the same instance:

```sh
.claude/skills/verify/scripts/code-tools-smoke.py <URL> <HOME>
```

The script of that turn calls the forecast tool twice and then `bash`. The check
approves `bash` over the REST API. Expect three `PASS` lines: the calls ran, the
printed lines are stored, and neither forecast summary, which the script does
not print, is in any row stored for the conversation. To see the approval card, send
"Please compare the forecasts" in the web chat and choose **Allow once**.

## 6. Check the terminal prompt

With an instance started with `--mcp-demo`:

```sh
.claude/skills/verify/scripts/cli-approval-smoke.py target/debug/assistant <HOME>
```

Run it last: it stops the instance's orchestrator worker, which could otherwise
claim the CLI's turn. It runs the CLI on a pseudo-terminal, takes the forecast
tool's allow rule away while it does, and answers `yes` as soon as the question
shows, then `y` and `yes` when the CLI asks. Expect three `PASS` lines.

## 7. Clean up, even on failure

```sh
.claude/skills/verify/scripts/stop-instance.sh <HOME>
```

It stops the web UI, the orchestrator and the scripted model, and deletes
`HOME`. Close the preview tab with `t3_preview_close`.

## Covered flows

| Flow                          | Steps                                                                                                                                                                            | Expect                                                                                                                                          |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| Space picker | From an editor with an unsaved draft, open the account menu and close the space picker | The same draft is visible. |
| Compact web chat | At 320×568 and 568×320, open the drawer, choose Skills from the account menu, then reopen the drawer | No bottom tabs or overflow. The pencil appears at the right of the chat header and the send arrow is visible. |
| Web sidebar | On `/chat` at 820 px select a space, reload, collapse navigation, open history, then open Account | Space choice persists, one list appears, Archived stays above the account menu while scrolling, and Settings opens from that menu |
| Web sign-in (password org)    | `URL/` → **Sign in** → email `admin@localhost` → Continue → password → Sign In                                                                                                   | `/oauth/register` 201, server email page, 303 to `/login/callback?code=…&state=…`, `/oauth/token` 200, lands on `/chat`                         |
| Native redirect (server side) | `POST /oauth/register` with redirect `com.cedricziel.assistant:/oauth/callback`, then `POST /oauth/authorize` (`org`, `email`, `password`, PKCE `S256`, `Origin: URL`) with curl | `303` with `location: com.cedricziel.assistant:/oauth/callback?code=…&state=…`                                                                  |
| MCP over stdio and HTTP       | `start-instance.sh --mcp-demo`, then `mcp-smoke.py <URL> <HOME>`                                                                                                                 | six `PASS` lines; the call returns "Sunny with a light breeze, 21°C in Berlin", the task completes with "It is sunny and 21°C in Berlin."       |
| `run-code` in a turn          | `make sandbox-runtime`, build, `start-instance.sh --mcp-demo`, then `run-code-smoke.py <URL> <HOME>`                                                                              | two `PASS` lines: a web turn and a scheduled turn both answer with `338350`                                                                     |
| Tools in `run-code`           | `make sandbox-runtime`, build, `start-instance.sh --mcp-demo`, then `code-tools-smoke.py <URL> <HOME>`                                                                           | three `PASS` lines: two forecasts and an approved `bash` call, and no unprinted result stored                                                                           |
| Terminal approval             | `start-instance.sh --mcp-demo`, then `cli-approval-smoke.py target/debug/assistant <HOME>`                                                                                       | three `PASS` lines: an early answer does not count, a bare `y` is asked again, `yes` runs the call                                                                      |
| MCP App rendering             | `cd crates/web-ui/e2e && ASSISTANT_BIN=$PWD/../../../target/debug/assistant npx playwright test -g "MCP Apps"` (starts its own server with the demo under `[mcp]`)               | 2 passed: the demo app renders below the `mcp__demo__get-forecast` chip, and **Save as favorite** gets `409`, a confirmation dialog, then `200` |
| Stop across processes | `start-instance.sh --mcp-demo`, then `stop-smoke.py <URL> <HOME>` (the web server cancels a turn the orchestrator process holds) | five `PASS` lines; `HOME/orchestrator.log` has "Turn cancelled; discarding result" |
| Apple save confirmation | Run the iOS variant in `test/widget/features/skills/skill_create_edit_screen_test.dart` with its fake notifier. | A successful creation returns to Skills, shows a temporary Cupertino confirmation, then dismisses it. |
| Secondary screens | Check Skills, Personas, Automations, Integrations, Agents and Webhooks at 320 and 1280 px. Open Admin → Invite at 568 × 320 with keyboard insets in the widget test. | Search, headings and lists align. Creation and setup actions are visible. Invite stays reachable without overflow. |
| Automation editor | At 400 px open **New Automation**, add an HTTP Request and resize to 1024 px and back. | Two steps and their connection survive. Each card has one drag handle, and the graph labels the second step Action. |
| Automation code step | `URL/workflows/new` → add **Code** (**Add node** or, narrow, **Add step**) → **Create** → edit the step, enter Python, **Apply** → **Create** → run it with `POST /api/workflows/{id}/test-run` | The first **Create** is refused for the empty step; the saved `code` node keeps its indentation; without a sandbox the run step notes "The sandbox is unavailable" |
| Conversation list and search  | `cd crates/web-ui/e2e && ASSISTANT_BIN=$PWD/../../../target/debug/assistant npx playwright test conversation-search` (static token, no session cookie)                           | 1 passed: the sidebar lists both conversations, and typing `lisb` leaves only "Lisbon trip planning"                                            |
| Integration tool listing | Against a local Streamable HTTP MCP server: `POST /api/integrations` (`layer: org`, `auth_kind: none`, its `connect_url`), then `POST /api/integrations/{id}/test`; change the server's tools and test again after 5 s | `integration_tools` in `HOME/.assistant/**/org.db` matches the latest `tools/list`, `read_only` from `readOnlyHint` |

Not covered yet: OIDC orgs (needs a local identity provider), the native
sign-in sheet itself (needs simulator access: Settings → Integrations →
Devices), `assistant login` device approval. A turn sent with `POST .../messages` while a
separate orchestrator runs it never sends its `done` SSE frame; wait on
`GET /api/conversations/{id}` instead. Add a row when you verify a new
flow.
