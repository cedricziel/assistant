# Configuration

This page lists the configuration files the `assistant` server reads, what
each one controls, and how to check them. It is for operators.

Configuration is split in two. `server.toml` holds settings for the whole
process. Each organization has its own `org.toml` for everything else. A
missing file means defaults.

## File layout

All paths are relative to `~/.assistant/`.

| File                       | Scope             | Sections                                                                                                                                                                                                                                                                        |
| -------------------------- | ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `server.toml`              | The whole process | `[bus]`, `[mcp]`, `[notifications]`, `[sandbox]`, `[browser]`                                                                                                                                                                                                                                |
| `orgs/<org-slug>/org.toml` | One organization  | `[llm]` (including `[llm.embeddings]`), `[agent]`, `[skills]`, `[observability]`, `[memory]`, `[compaction]`, `[learning]`, `[titling]`, `[suggestions]`, `[permissions]`, `[workflows]`, `[ui]`, `[signal]`, `[slack]`, `[mattermost]`, `[nextcloud]`, `[matrix]`, `[transcription]`, `[tts]` |

What the `server.toml` sections do:

- `[bus]` selects the message bus backend, `sqlite` or `nats`.
- `[mcp]` lists external MCP servers under `[[mcp.servers]]`. Their tools and
  skills are offered in every space. A server name must not start with `org_`,
  `space_` or `user_`. Those prefixes belong to integration tools, and the file
  fails to load otherwise. `tool_timeout_secs` sets how long a tool call to a
  server may take, 120 seconds by default; 0 makes the file fail to load.
  A server's `tools` table sets single tools to `allow`, `ask` or `block`; any
  other value makes the file fail to load.
  Skills these servers publish are verified and cached under
  `~/.assistant/cache/mcp-skills/`, which is not backed up. For the keys
  and behavior, see [MCP](../mcp.md#connect-external-mcp-servers).
- `[notifications]` holds the Web Push VAPID keys. The web UI generates them on
  first start and writes them back to this file.
- `[sandbox]` caps how many `run-code` and workflow code step runs the process
  holds, for all organizations together. An unknown key or a value out of range makes startup
  fail. See [Code execution](../code-execution.md#for-the-whole-server).
- `[browser]` configures the `browser` tool. See [Browser](#browser).

`[agent]` in `org.toml` sets the Persona id. `[observability]` has
`trace_content`.

Org slugs may contain only letters, digits, `-` and `_`. Anything else is
rejected.

Annotated examples are `server.toml` and `org.toml` at the repo root. Release
archives and packages include them, and Docker images put them at
`/etc/assistant/server.toml.example` and `/etc/assistant/org.toml.example`.

### Models for regenerate

`[llm] available_models` is an optional list of model names. The web UI
offers them next to `[llm] model` when a member regenerates a reply, and
`GET /api/models` returns them with the default first. A model that is not
the default or on the list is rejected with 400.

```toml
[llm]
model = "claude-sonnet-4"
available_models = ["claude-opus-4", "gpt-5"]
```

Every model runs with the org's provider kind, endpoint and credentials, so
list only names that provider serves. The list is the cost control: any
member with write access to a space may use any listed model, so an admin
decides what is offered by editing `org.toml`. The choice applies to that one
reply and does not change the conversation's `/model` setting. Unset, only
the default model is offered.

### Embeddings

`[llm] embedding_model` is optional. Unset, the chat provider's default
applies: Ollama `nomic-embed-text`, OpenAI `text-embedding-3-small`,
OpenRouter `openai/text-embedding-3-small`.

`[llm.embeddings]` picks a separate embedding provider: `ollama`,
`openai`, `openrouter` or `voyage`, with optional `model`, `base_url` and
`api_key`. See [OpenRouter embeddings](../openrouter.md#embeddings).

## How files are loaded

- The server reads `server.toml` once at startup.
- The server reads an org's `org.toml` the first time a space of that org is
  used, then caches it until the process exits. Restart to pick up edits.
- A space takes its LLM provider and settings from the org it belongs to. Two
  orgs can use different providers.
- A file that cannot be read or parsed is an error that names the file. For
  `server.toml` startup fails. For `org.toml` the first use of that org fails.

The first org is `default`. The `assistant` CLI REPL, one-shot commands and the
messenger interfaces run under the `default` org.

Two web UI settings are still read from the `default` org only, not per org:
the process-wide voice providers (`[transcription]`, `[tts]`) and the
Persona behind the A2A agent card.

## Overrides

These flags override the matching setting of every org:

| Flag             | Command           | Overrides            |
| ---------------- | ----------------- | -------------------- |
| `--llm-provider` | web UI            | `[llm]` provider     |
| `--llm-model`    | web UI            | `[llm]` model        |
| `--llm-base-url` | web UI            | `[llm]` base URL     |
| `--agent`        | web UI            | `[agent]` Persona id |
| `--persona`      | `assistant` (CLI) | `[agent]` Persona id |

## Follow-up suggestions

After a web chat turn completes, the server can make one short extra call to
the org's main LLM and offer the result as tappable follow-up prompts. It is
on by default.

```toml
[suggestions]
enabled = true        # master switch
max_suggestions = 3   # 1..=5; values outside are clamped
timeout_secs = 10     # 1..=15; values outside are clamped; budget for the whole phase
```

- **Cost.** One non-streamed call per completed web turn, with at most 1 000
  characters each of the last user message and the answer as input and a few
  short lines as output. It is recorded as a GenAI span with
  `assistant.feature = "follow_up_suggestions"`.
- **Timing.** The call starts after the answer has been sent, so it never delays
  the answer or the push notification. The chat stream closes at `done`;
  suggestions arrive as a `suggestions` event on the run's replay stream.
  A call that outlasts `timeout_secs`, or whose client has left (no replay
  subscriber two seconds after `done`), is dropped and nothing is stored.
- **Ollama.** On a single GPU the extra call can briefly hold up the user's next
  message. Set `enabled = false` if that matters more than the chips.
- **Which turns.** Only turns sent from the web chat (send, and later edit and
  regenerate). Voice messages, `quick-message` and messenger, CLI, MCP,
  scheduler and A2A turns never make the call. There is no setting for this.
- **Reopening.** Suggestions live in the run's event log (24 hours). They are not
  restored when a conversation is opened from history.

Set `enabled = false` to turn the feature off. No call is made then.

## Generative UI surfaces

`[ui]` controls which hosts a generative-UI surface may use. Both lists are
optional and empty by default. They apply to one org.

```toml
[ui]
image_hosts = ["images.example.com"]
link_hosts = ["docs.example.com"]
```

- **`image_hosts`** limits surface images to these `https:` hosts. Unset or
  empty allows any `https:` host. A host that serves an image can see the
  user's IP address and when the image loaded, so an org that cares should list
  only hosts it trusts. Images attached to the conversation are always allowed.
  The server enforces this list; clients never receive it.
- **`link_hosts`** lists hosts whose `openUrl` links open without a
  confirmation prompt. Entries are exact host names, matched without regard to
  case. Unset or empty means every link asks first. This only skips the prompt;
  it does not change the URL policy, which still allows only `https:` and
  `mailto:` targets. The web app reads the list from `GET /api/capabilities`.

See [Generative UI](../chat/generative-ui.md) for what surfaces are and how
they behave.

## Workflow HTTP requests

`[workflows]` controls which hosts the `http_request` steps of an org's
workflows may reach. Both lists are empty by default, which allows every host.

```toml
[workflows]
http_allowed_hosts = ["api.example.com"]
http_blocked_hosts = ["metadata.internal"]
```

- **`http_allowed_hosts`** limits requests to these hosts.
- **`http_blocked_hosts`** lists hosts that requests never reach. A host on both
  lists is blocked.

Entries are exact host names or IP addresses, without a scheme or port, matched
without regard to case. Subdomains need their own entry. The server checks host
names, not the addresses they resolve to. Redirects are checked too: a step
fails if a response redirects to a host that the lists do not allow.

## Code sandbox

`run-code` and workflow code steps run Python in a sandbox. Process-wide caps
go in `server.toml`, and every organization shares them:

```toml
[sandbox]
max_concurrent_runs = 4
max_unfinished_runs = 6
queue_timeout_secs = 30
```

- **`max_concurrent_runs`** is the number of runs that execute at once
  (1 to 512). A run that waits for an approval gives up its place until it
  goes on.
- **`max_unfinished_runs`** is the number of runs started and not finished,
  including waiting ones (1 to 1024). Runs above it get a busy result. It also
  caps how many execute. A run that waits for an approval counts towards it.
- **`queue_timeout_secs`** is how long a new run waits for its first turn to
  execute (1 to 3600). A run that goes on after an approval waits for a turn
  again without this limit. `code_max_total_secs` still ends it.

The limits of one run go in `org.toml`:

```toml
[permissions.limits]
code_max_instructions = 50000000000
code_max_active_secs = 120
code_max_memory_mb = 128
code_max_output_chars = 50000
code_max_tool_calls = 100
code_max_total_secs = 1800
shell_max_command_memory_mb = 128
```

- **`code_max_instructions`** limits CPU work.
- **`code_max_active_secs`** limits the time a run executes (1 to 3600). Time
  in which the run only waits for an approval does not count.
- **`code_max_total_secs`** limits the whole of a run, waits included (1 to
  86400). It counts from the moment the run gets its first turn to execute, so
  the wait for that turn (`queue_timeout_secs`) is not part of it. A run that
  reaches it stops, and an approval still open is cancelled.
- **`code_max_memory_mb`** limits the script's memory (1 to 4096).
- **`code_max_output_chars`** limits the characters of each output that reach
  the model.
- **`code_max_tool_calls`** limits the tool calls of one run. A run that makes
  ten times as many requests, and at least 1000, is stopped. Refused and
  cancelled requests count.
- **`shell_max_command_memory_mb`** limits the memory of the commands a shell
  script starts, together (1 to 4096). The shell itself has
  `code_max_memory_mb`. A run stops as out of memory when either is reached,
  even if the script would have carried on.

### Memory

With the default settings, plan for up to 4 GB on top of the server's own
memory. On x86-64 Linux with glibc, one run built to hold as much as it can
took up to 590 MB, and two at once took 1.1 GB. The figure for six runs is a
sum, not a measurement. Other platforms are not measured.

If you raise a setting, add:

| Setting | Extra memory |
| --- | --- |
| `max_unfinished_runs` | 600 MB for each run |
| `code_max_memory_mb` | about 2 MB for each MB, for each unfinished run |
| `code_max_tool_calls` | nothing beyond 600 MB for each unfinished run |
| `shell_max_command_memory_mb` | about 1 MB for each MB, for each unfinished shell run (not measured) |
| `max_concurrent_runs` | nothing, while it is at most `max_unfinished_runs` |

These are estimates from single-setting measurements. See design D3 of the
`sandboxed-code-execution` change for how each was measured.

## Browser

The `browser` tool opens web pages in a headless browser. It is offered when
Chrome, Chromium or Edge is installed on the machine that runs the server, on
Linux and macOS. The defaults in `server.toml`:

```toml
[browser]
enabled = true
max_sessions = 4
idle_timeout_secs = 300
```

- **`enabled`** turns the tool off when `false`.
- **`executable`** is the path of the browser to run. Without it, the server
  looks in `PATH` and, on macOS, in `/Applications`.
- **`max_sessions`** is how many browsers run at once, one for each
  conversation (1 to 64). Each can use several hundred megabytes of memory.
- **`idle_timeout_secs`** is how long an unused browser stays open
  (10 to 3600).

Each browser starts with an empty profile, which is deleted when it closes. To
decide which pages it may open without asking, see
[Browser rules](../tool-permissions.md#browser-rules).

Most containers block the sandbox that the browser puts around web pages. The
tool then reports `No usable sandbox!`. Allow user namespaces in the container
to fix it. Running without that sandbox lets a malicious page attack the
server. If you accept that, set `executable` to a script that starts the
browser with `--no-sandbox`.

## Checking your configuration

```sh
assistant doctor
```

The `Configuration` check parses `server.toml` and every `orgs/*/org.toml`.
It reports each file that fails, with the parse error. If it finds no config
files, it warns that the server is using defaults.

`assistant backup` archives `server.toml` and every `orgs/*/org.toml`.

## Moving from config.toml

Earlier releases read one `~/.assistant/config.toml`. The server no longer
reads it. There is no fallback and no automatic migration, and a leftover file
is ignored. Split it by hand:

1. Copy `[bus]`, `[mcp]` and `[notifications]` into `~/.assistant/server.toml`.
2. Copy everything else into `~/.assistant/orgs/default/org.toml`.
3. Delete `~/.assistant/config.toml`.
4. Run `assistant doctor` and restart the server.

The `[self_improvement]` section is gone. It had no effect, so drop it.

## See also

- `docs/backup.md` for `assistant backup` and `assistant restore`.
- `docs/adr/adr-0007-multi-user-orgs.md` for the org and space model.
