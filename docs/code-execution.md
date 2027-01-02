# Code execution

The `run-code` tool runs Python 3 that the model writes, in a sandbox inside the server process. The model can use it to calculate, to parse text and to convert data instead of working those out itself. [Workflow code steps](#workflow-code-steps) run in the same sandbox, without a model.

## Which builds have it

A server offers `run-code` only when its build embeds the sandbox runtime. Release archives, packages, Docker images and the macOS app embed it. A build from source embeds it only after `make sandbox-runtime`.

To build a binary that has it, run:

```sh
make sandbox-runtime
make build-release
```

`make sandbox-runtime` runs on Linux and macOS and needs the `zstd` command. It downloads pinned parts of the runtime and precompiles them for the CPU architecture of the machine. `make build-release` also builds the web app, so it needs Flutter.

To check that a binary can run code, run:

```sh
assistant sandbox check
```

It prints `sandbox ok` and exits with status 0. It exits with status 1 and says why when the build has no runtime or the runtime does not work. It does not read or write `~/.assistant`.

To read the licences of what the sandbox embeds, run:

```sh
assistant sandbox notices
```

At startup, a server without the runtime logs one warning. A server whose runtime does not load logs one error with the reason. Both start and work, without `run-code`, and their workflow code steps fail.

## What the model gets back

The tool takes one argument, `code`. Top-level `await` works. The reply has these parts, each only when it is not empty:

| Part        | Content                                                        |
| ----------- | -------------------------------------------------------------- |
| `stdout`    | What the code printed.                                         |
| `stderr`    | What the code wrote to standard error.                         |
| `traceback` | The Python traceback, when the code raised or did not compile. |
| `result`    | The value of the variable `result`, as JSON of at most 1 MB.   |

Each part keeps its last `code_max_output_chars` characters and says when it was cut.

### Examples

Calculate and return a value:

```python
import statistics

latencies = [12.4, 9.8, 31.0, 11.2]
print(f"{len(latencies)} samples")
result = {"median": statistics.median(latencies), "max": max(latencies)}
```

Convert a time between time zones:

```python
from datetime import datetime
from zoneinfo import ZoneInfo

meeting = datetime(2027, 3, 15, 9, 0, tzinfo=ZoneInfo("America/New_York"))
result = meeting.astimezone(ZoneInfo("Europe/Berlin")).isoformat()
```

Use a scratch file:

```python
import csv

with open("/tmp/sales.csv", "w", newline="") as f:
    csv.writer(f).writerows([["region", "total"], ["north", 120], ["south", 95]])

with open("/tmp/sales.csv", newline="") as f:
    result = sum(int(row["total"]) for row in csv.DictReader(f))
```

## Tools in code

During a turn, the code can call some of the turn's tools. A script can then filter or combine results and print only what the model needs. [Where results go](#where-results-go) says what happens to the rest.

The model calls a tool with `await tools.<name>(parameter=value)`, with keyword arguments only. The name is the tool's name with every character that is not an ASCII letter, a digit or `_` written as `_`: `file-read` is `file_read`. Two tools that end up with the same name are both left out. The description of `run-code` lists the names that the code of the current turn can call.

A call returns the tool's text as a `str`. An MCP tool that returns structured content gives a `dict` instead. A call raises `ToolDenied` when it is not permitted, and `ToolError` when the tool fails or the call cannot be made.

This script uses the forecast tool of the example server in [`examples/mcp-apps-demo`](../examples/mcp-apps-demo), connected as `demo`:

```python
import asyncio

berlin, london = await asyncio.gather(
    tools.mcp__demo__get_forecast(city="Berlin"),
    tools.mcp__demo__get_forecast(city="London"),
)
warmest = max(berlin, london, key=lambda day: day["temperature"])
print("warmest:", warmest["city"])
try:
    note = await tools.bash(command="echo noted")
    print(note.strip())
except ToolDenied as reason:
    print("not run:", reason)
```

### Which tools

Code can call MCP tools, `file-read`, `file-write`, `file-edit`, `file-search`, `web-search`, `web-fetch` and `bash`, and only those that the turn itself can use. It cannot call `run-code` or `run-shell`, start a subagent, ask the user a question, or use `memory`, `schedule` or `skill`.

An MCP client that calls `run-code` directly gets no tools, and neither does a [workflow code step](#workflow-code-steps).

### Denials and approvals

Each call is checked like a call the model makes itself: the same rules, saved answers and prompts apply. See [Tool permissions](tool-permissions.md).

A call that nothing has decided asks the person watching the turn, one call at a time. The approval appears under the `run-code` call. On a turn that cannot ask, such as a scheduled task or a subagent, the call raises `ToolDenied`. A script cannot keep asking; see [What an approval shows](tool-permissions.md#what-an-approval-shows).

While the code waits only for an approval, `code_max_active_secs` does not count. `code_max_total_secs` does, and an approval still open when it is reached is cancelled. Stopping the turn cancels the open approval, and no further call runs.

A run makes at most `code_max_tool_calls` calls, and at most 8 tools run at once.

### Where results go

The conversation stores what the script prints and returns. A call that a rule allows leaves only its tool, status and duration there, not its arguments. Files that a tool returns are attached to the turn.

The model does not get a result that the script does not print, and metrics and the trace spans of the calls hold neither arguments nor results. A result can still be stored, sent or logged:

- An approval stores the arguments it shows, including any earlier result that the script put in them. An **Allow always** answer can save part of them in the rule.
- An error that the script does not catch is returned with its traceback, which the conversation stores and the model gets. The error text of a tool can quote what the tool was given.
- `tool.result` webhooks get the result of each call that ran, cut to 16 KiB.
- While a skill is active, its execution log keeps the error text of a failed call.
- A result that the script passes to another call goes to that tool. If a [decision model](tool-permissions.md#decision-model) judges that call, its provider gets the call too.
- A call whose arguments do not fit the tool's parameters is logged at `warn` level, with the value that did not fit.
- At `debug` level, the log can also hold what a call was given, such as the command that `bash` runs or the path that a file tool opens.

## What the code can reach

The code can use the Python standard library and the time zone database. No other packages are installed.

It can read and write files in two folders, `/data` and `/tmp`. Both are in memory and empty at the start of every run. Together they hold at most 16 MiB in 1,024 files and folders, and a path is at most 256 bytes long. All the directory listings of one run together can return at most 64 MiB of entries.

The code cannot reach:

- the network
- files on the server, including the agent's workspace
- the server's environment variables
- other processes, and it cannot start one
- other tools than the ones in [Tools in code](#tools-in-code)

A tool that the code calls has its own reach: an allowed `bash` or `web-fetch` call goes as far as it would for the model.

Nothing is kept between runs.

## Workflow code steps

A workflow can run Python between its steps. A `code` step is an action node whose `code` runs in the same sandbox as `run-code`, under the same limits and the same [permission rules](#who-can-run-it). The code has two more variables:

| Variable  | Content                                                              |
| --------- | -------------------------------------------------------------------- |
| `trigger` | The run's trigger payload.                                           |
| `steps`   | The output of each earlier step that recorded one, keyed by node id. |

The value of `result` becomes the step's output. The step takes the `success` edge when the code ends normally. It takes the `failure` edge when the code raises, reaches a limit or does not run, and when `result` is not JSON or is longer than `code_max_output_chars` characters as JSON. A code step cannot call tools.

### Example

This workflow reads a status document, checks it with code, and starts an assistant turn when a component is down. The code raises to take the `failure` edge. The status document has this form:

```json
{ "components": [{ "name": "api", "status": "operational" }] }
```

Send the workflow to `POST /api/workflows`, with the address of your status document:

```json
{
  "name": "Status check",
  "active": true,
  "graph": {
    "nodes": [
      { "id": "start", "kind": "trigger", "config": { "type": "manual" } },
      {
        "id": "fetch",
        "kind": "action",
        "config": {
          "type": "http_request",
          "method": "GET",
          "url": "https://status.example.com/components.json"
        }
      },
      {
        "id": "check",
        "kind": "action",
        "config": {
          "type": "code",
          "code": "components = steps['fetch']['body_json']['components']\ndown = [c['name'] for c in components if c['status'] != 'operational']\nassert not down, f'down: {down}'\nresult = {'checked': len(components)}"
        }
      },
      {
        "id": "alert",
        "kind": "action",
        "config": {
          "type": "assistant_turn",
          "prompt": "The status check failed. Write a short reminder to look at the status page."
        }
      }
    ],
    "edges": [
      { "from": "start", "to": "fetch" },
      { "from": "fetch", "to": "check", "on": "success" },
      { "from": "fetch", "to": "alert", "on": "failure" },
      { "from": "check", "to": "alert", "on": "failure" }
    ]
  }
}
```

`POST /api/workflows/{id}/test-run` starts a run. `GET /api/workflows/{id}/runs/{run_id}` shows what each step did: its note holds what the code printed and the traceback, and its output holds `result`.

An `assistant_turn` step sends its `prompt` as it is written. It does not see `trigger` or `steps`.

## Who can run it

`run-code` is allowed by default, on every kind of turn, including scheduled tasks and other turns that cannot ask a person. MCP clients see it too.

To turn it off for an organization, add this to its `org.toml`:

```toml
[permissions]
deny = ["run-code"]
```

With `ask = ["run-code"]` instead, a person approves each run, and a turn that cannot ask is refused. See [Tool permissions](tool-permissions.md).

Both rules also stop workflow code steps, which cannot ask a person. Only the organization's rules apply to them, not a user's saved rules. A changed rule takes effect after a restart.

### The `run-shell` tool

`run-shell` runs a shell script in the same sandbox and has its own rule. It is also allowed by default, and MCP clients see it. A `deny` or `ask` rule for `run-code` or `bash` does not cover `run-shell`, so if you denied one of them, you may want to deny `run-shell` too:

```toml
[permissions]
deny = ["run-code", "run-shell"]
```

A rule for `run-shell` covers neither `run-code` nor `bash`.

A script calls a tool as a `tools.<name>` command, with the same [names](#tools-in-code) and the same [set of tools](#which-tools) as Python code, and each call is checked on its own.

## Limits

### Per run

Set these in an organization's `org.toml`:

```toml
[permissions.limits]
code_max_instructions = 50000000000
code_max_active_secs = 120
code_max_total_secs = 1800
code_max_memory_mb = 128
code_max_output_chars = 50000
code_max_tool_calls = 100
```

| Key                     | Default       | Range      | Meaning                                                                                 |
| ----------------------- | ------------- | ---------- | --------------------------------------------------------------------------------------- |
| `code_max_instructions` | `50000000000` | 1 or more  | CPU work, counted in WebAssembly instructions.                                          |
| `code_max_active_secs`  | `120`         | 1 to 3600  | Seconds the code may run. Waiting in the queue or for an approval does not count.       |
| `code_max_total_secs`   | `1800`        | 1 to 86400 | Seconds from the moment the code starts to execute until it is stopped, waits included. |
| `code_max_memory_mb`    | `128`         | 1 to 4096  | Memory of the Python interpreter.                                                       |
| `code_max_output_chars` | `50000`       | 1 or more  | Characters of each part of the reply that reach the model.                              |
| `code_max_tool_calls`   | `100`         | 1 or more  | Tool calls one run may make.                                                            |

A run that reaches a limit stops, and the reply names the limit. At the instruction or time limit the output is lost. A script that exits the interpreter or crashes it also loses its output.

### For the whole server

These limits are shared by every organization and space. Set them in `server.toml` and restart the server:

```toml
[sandbox]
max_concurrent_runs = 4
max_unfinished_runs = 6
queue_timeout_secs = 30
```

| Key                   | Default | Range     | Meaning                                             |
| --------------------- | ------- | --------- | --------------------------------------------------- |
| `max_concurrent_runs` | `4`     | 1 to 512  | Runs that execute at once.                          |
| `max_unfinished_runs` | `6`     | 1 to 1024 | Runs that execute or wait for their turn.           |
| `queue_timeout_secs`  | `30`    | 1 to 3600 | Seconds a run waits for a free slot before it ends. |

When the server has no room, the model, or the workflow step, is told that the sandbox is busy and that the code did not run. One organization can use all the slots.

## Server memory

A run can make the server hold more than `code_max_memory_mb`, because the scratch folders, open files and output live outside the interpreter. With the default limits, plan for up to 4 GB on top of the server's normal use. Lower `max_unfinished_runs` on a small machine. See [Memory](operations/configuration.md#memory) for the cost of each setting.

## Files on disk

The server unpacks the runtime into `cache/sandbox/` in `~/.assistant/`, readable only by its own user. It checks the files against the copy in the binary at every start. Backups leave them out.
