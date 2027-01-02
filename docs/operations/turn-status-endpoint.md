# Turn Status & Cancel Endpoints

Two REST endpoints expose the authoritative server-side state of an
in-flight conversation turn, plus a way to cancel one. They live
under the conversations API and use the same bearer-token auth as
every other `/api/...` route.

## Endpoints

### `GET /api/conversations/{conversation_id}/turns/{turn_id}/status`

Returns the authoritative state of the named turn. The `turn_id`
matches the `run_id` emitted in the SSE `run_started` event (and in
the `X-Run-Id` response header on the streaming send endpoint).

**Response 200** — `TurnStatusResponse`:

```json
{
  "turn_id": "8c1f5e0e-…",
  "conversation_id": "0a2b…",
  "state": "running" | "awaiting_input" | "completed" | "errored" | "unknown",
  "last_event_at": "2026-05-18T07:30:00Z" | null,
  "last_event_kind": "token" | "tool_result" | "done" | "agent_error" | … | null
}
```

`last_event_at` and `last_event_kind` are `null` only when the
state is `unknown` (no events recorded for that turn id).

### `POST /api/conversations/{conversation_id}/turns/{turn_id}/cancel`

Idempotent. Cancels the turn in whichever process runs it and returns the
**current** turn status. A 200 response does not report whether the cancel
reached the turn. The cancellation propagates asynchronously — see
[State machine](#state-machine).

Cancelling a turn that is already `completed`, `errored`, or
`unknown` is a no-op that simply returns the current status.

The server fires the cancellation only when the run's recorded
conversation matches `{conversation_id}`. Naming another conversation's
run id returns `state: "unknown"` and leaves that run untouched.

**Response 503** — `ErrorBody`. The cancel could not be recorded and nothing
was stopped. Send it again. A write that was still waiting for the database can
land after this answer and stop the turn after all.

## State machine

```
            submit_turn registered                    POST .../cancel
                       │                                      │
                       ▼                                      ▼
    ┌───────────────────────────┐    cancel_turn        ┌────────────┐
    │         running           │ ──────────────────────│  errored   │
    │ (run_started, token,      │     fires token       │ (last:     │
    │  tool_result, thinking,   │ ────────────────►     │ agent_error│
    │  subagent_*, status)      │                       │ reason:    │
    └─────────────┬─────────────┘                       │ cancelled) │
                  │                                     └────────────┘
                  │ DoneEvent persisted
                  ▼
            ┌───────────┐
            │ completed │
            └───────────┘

  unknown ←── never seeded, GC'd, or conversation_id mismatch
```

Source of truth: the `conversation_events` table (`assistant-storage`).
The status endpoint derives state from which terminal rows exist for the
turn, not from the kind of the last row:

- any `agent_error` row → `errored`
- else any `done` row → `completed`
- else any `interaction_requested` row without an `interaction_resolved` row
  of the same `interaction_id` → `awaiting_input`
- else → `running`
- no events for the turn id → `unknown`
- conversation id on the first row doesn't match the path → `unknown`
  (guards against turn-id collision across conversations)

Terminal rows take precedence over non-terminal ones:
`errored` > `completed` > `awaiting_input` > `running`. `awaiting_input` depends
on which rows exist, not on the last one, so a later `status` or
`surface_update` row does not hide a pending interaction.

`last_event_kind` and `last_event_at` describe the most recent row, and
`done` is no longer always the last frame of a run. A completed turn can end
with `last_event_kind: "suggestions"`, for example. The status stays
`completed`. The POST stream still closes at `done`; the run's replay stream
stays open until the run finishes (see
[ADR-0024](../adr/adr-0024-run-bounds-replay-stream.md)).

## Voice turns

`POST /api/conversations/{id}/voice` runs on the same turn runner as the
text send endpoint, so a voice turn has a run id, is cancellable and is
replayable:

- The response carries the run id in `X-Run-Id`.
- The SSE stream opens with `run_started` (sequence 0), then `transcript`
  (sequence 1, `{"role":"user","content":"…"}`), then the reply frames.
- Every frame, `transcript` included, is persisted under the run id, so
  `GET .../runs/{run_id}/events/stream?since=0` replays the whole turn.
- `POST .../turns/{run_id}/cancel` ends the stream with
  `agent_error {"reason":"cancelled"}`. A failed turn ends with
  `agent_error {"reason":"error"}`, never `done`.
- Voice turns offer no follow-up suggestions.

The run id only reaches the client once transcription has finished, because
the response is not sent before then.

## Cancel semantics

When `cancel_turn` is invoked:

1. If a worker in this process runs the turn, its `CancellationToken` fires
   at once. The orchestrator then records the cancel in the
   `turn_cancellations` table of the space database, and retries a failed write
   for up to 2 s. A worker or a waiting `submit` in another process reads the
   record within 200 ms.
2. The worker's `tokio::select!` aborts the in-flight future on the
   next yield point (i.e. between an LLM token batch, a tool call, or
   a subagent dispatch — never mid-syscall).
3. `submit_turn` (the inner waiter in the runtime) waits for the worker to let
   go of the turn, then returns an error whose message contains
   `TURN_CANCELLED_MARKER` ("turn_cancelled"). After 2 s without that
   confirmation it returns anyway and logs a warning.
4. The SSE handler in `crates/web-ui/src/api/messages.rs` catches that
   marker and emits a final terminal event:

   ```json
   event: agent_error
   data: {
     "reason": "cancelled",
     "message": "Turn cancelled by user",
     "partial_content": "…tokens streamed before cancel…"
   }
   ```

5. The event is persisted to `conversation_events` so subsequent
   status reads return `state=errored` with `last_event_kind=agent_error`.

### Cancel before a worker claims the turn

A cancel also takes effect while the turn request is still waiting for
a worker (every worker busy). The worker that later claims the request, or
receives it again, acknowledges and skips it without running the LLM or any tool, and
touches no other turn's token sink. The SSE stream does not wait for
that: the runner races the turn result against the event stream and
ends at once with

```json
event: agent_error
data: {
  "reason": "cancelled",
  "message": "Turn cancelled by user",
  "partial_content": "",
  "user_message_persisted": false
}
```

`user_message_persisted: false` is present only for this case. The turn
never started, so its user message was never saved; clients show the
message as failed with a Retry action. The field is omitted for a turn
cancelled after it started.

### Partial-output preservation

A turn cancelled after it started keeps what the user saw. The runtime
persists the text streamed up to the cancel as the turn's assistant
message, marked `finish_reason: "cancelled"`. When nothing had streamed
yet, it persists the placeholder `_Stopped._` instead, so history and the
next LLM turn always contain a reply. The final `agent_error` event
carries that text as `partial_content` and the row's id as `message_id`:

```json
event: agent_error
data: {
  "reason": "cancelled",
  "message": "Turn cancelled by user",
  "partial_content": "…tokens streamed before cancel…",
  "message_id": "…assistant message uuid…"
}
```

- If the worker had already saved the turn's final answer when the cancel
  was observed, nothing is saved twice: `message_id` names that answer and
  its `finish_reason` stays unset.
- If saving fails, the event is still emitted with `partial_content` and
  without `message_id`.
- A turn cancelled before it started persists no assistant row, not even
  the placeholder (see above).
- A stopped first turn is still auto-titled: the runtime announces
  `turn.completed` for the saved reply, so the title generator runs under
  its usual eligibility rules.
- `GET /api/conversations/{id}` lists the row with `finish_reason:
  "cancelled"`.

### Failures

- **The write fails and no worker in this process runs the turn.** Nothing
  stops. The endpoint answers 503, the app shows "Couldn't stop this reply. Try
  again." and `/stop` answers "Could not stop the turn."
- **The write fails and a worker in this process runs the turn.** The turn
  stops, even if it was still being claimed. The worker retries the write
  before it acknowledges the request, for at most 5 s in total. If every
  attempt fails, it logs an error and acknowledges anyway.
  The process remembers the last 256 such cancels and skips a redelivery.
  Another process, or this one after a restart, does not know of the cancel and
  runs a redelivered request.
- **A worker cannot claim the turn**, so it cannot tell whether someone stopped
  it. It defers the turn. On the last delivery (the 10th) it publishes a
  failure result instead, so the submitter does not wait for the timeout.
- **`submit` cannot read the turn result.** It retries for 30 s, then cancels
  the turn and returns the error.
- **A worker crashes.** Its share of the turn is never released. A later Stop
  still takes effect, but can wait 2 s, and answers "cancelled" for a turn that
  has ended.

A submit timeout records a cancel in the same way, so a timed-out turn that no
worker claimed never starts.

## Auth and idempotency

- Both endpoints are mounted under `/api` and apply the
  conversation-scoped auth middleware (bearer token).
- Cancel is idempotent: re-issuing it on a terminal turn is a no-op.
  Re-issuing it on a still-running turn (after a previous cancel
  succeeded) is harmless — the token's `cancel()` is a no-op once
  triggered.

## Client integration

The Flutter app uses these endpoints in two flows:

1. **Stalled stream probe** — the 12 s initial-stall watchdog in
   `ChatNotifier` now calls `getTurnStatus` instead of cancelling the
   SSE stream on a heuristic. A `running` response keeps the sink
   open (server is healthy, the issue is iOS Dio buffering); any
   other state triggers the legacy recovery path.

2. **User-initiated Skip** — once the in-flight turn has been silent
   past `kTurnStallThreshold` (30 s), the progress card surfaces a
   "Skip" button. Tapping it calls `cancelTurn`. The fire-and-forget
   flow lets the SSE stream's terminal `agent_error` reconcile the
   UI state through the normal post-turn cleanup.

See `docs/development/chat-stream-probe.md` for the client-side
specifics.

## Observability

Each turn already has an OpenTelemetry span via
`crate::otel_spans::start_interface_root_context`. The
`submit.request_id` attribute is now equal to the SSE `run_id`
(post-stack PR #850) so traces, logs, and SSE events can be
correlated by a single id.

When a turn is cancelled, the worker log includes:

```
INFO cancel_turn: cancelled in-flight turn request_id=<run_id>
INFO Turn cancelled; discarding result conversation_id=<id>
INFO submit_turn waiter state submit_state=cancelled
```

These are the two markers operators can grep for to count
cancellations in a given window.
