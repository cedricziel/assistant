# Spec Delta

## Purpose

Lets sandboxed code call the Persona's tools, so one script can combine many calls, without weakening the permission checks on any of them.

## ADDED Requirements

### Requirement: Code can call tools

Within a turn, sandboxed code SHALL be able to call each callable tool as `await tools.<name>(...)` with keyword arguments matching the tool's parameters. The call SHALL return the tool's structured data as Python values when the tool is an MCP tool that provides it, and otherwise its text.

#### Scenario: Combine two calls

- **WHEN** a script calls two tools, filters both results and prints one line
- **THEN** the tool result given to the LLM SHALL contain that line AND SHALL NOT contain the unprinted results

#### Scenario: Calls in parallel

- **WHEN** a script awaits several tool calls with `asyncio.gather`
- **THEN** every call SHALL complete and return its own result

### Requirement: Tool names map to Python names

A tool name SHALL be exposed with every character other than an ASCII letter, a digit or `_` replaced by `_`, and a leading digit replaced too, so `file-read` becomes `tools.file_read`. Tools whose names collide after this change SHALL all be left out, and a warning SHALL name them.

#### Scenario: Kebab-case name

- **WHEN** the code awaits `tools.file_read(path="notes.md")`
- **THEN** the call SHALL run the `file-read` tool

#### Scenario: Collision

- **WHEN** two tools map to the same Python name
- **THEN** neither SHALL be callable from code

### Requirement: Only opted-in tools are callable

A tool SHALL be callable from code only when it is marked as callable and the current turn offers it to its model. A tool that the provider's hosted version replaces for the model SHALL stay callable from code. Tools SHALL NOT be callable by default. MCP tools SHALL be callable. `run-code`, `run-shell`, Subagent Process tools, and tools that prompt the user or render to the client SHALL NOT be callable.

#### Scenario: Recursion

- **WHEN** the code tries to call `run-code`
- **THEN** the call SHALL fail because the tool does not exist in the sandbox

#### Scenario: Turn restricts tools

- **WHEN** the turn's allowed tools leave out `web-fetch`
- **THEN** the code SHALL NOT be able to call `web-fetch`

#### Scenario: Turn withholds a tool from its model

- **WHEN** a messenger turn with a reply tool leaves `post` tools out of what it offers the model
- **THEN** the code SHALL NOT be able to call them either

#### Scenario: Web tool hosted by the provider

- **WHEN** the provider hosts web search, so the model is not offered `web-search`
- **THEN** the code SHALL still be able to call `web-search`, through the permission pipeline

### Requirement: Nested calls pass the permission pipeline

Every tool call from code SHALL be evaluated by the same permission pipeline as a direct call, with the same rules, saved rules, decision model and turn identity. Approval of `run-code` SHALL NOT imply approval of any nested call.

#### Scenario: Denied nested call

- **WHEN** a deny rule matches a nested call
- **THEN** the tool SHALL NOT run AND the script SHALL receive an exception with the denial reason

#### Scenario: Unattended turn

- **WHEN** a scheduled turn's script calls `web-fetch` and no rule allows it
- **THEN** the call SHALL be denied AND the script SHALL be able to catch the exception and continue

#### Scenario: Every path is checked

- **WHEN** the same script runs on a web turn, a messenger turn and a Subagent Process turn
- **THEN** each nested call SHALL be evaluated on all three

### Requirement: Nested calls do not outlive their run

A nested call SHALL NOT outlive the tool call that allowed it. When that call ends, its turn is cancelled, or the Subagent Process running it is terminated, calls in flight SHALL be stopped and later calls refused, and no approval SHALL be asked for afterwards.

#### Scenario: Subagent Process terminated

- **WHEN** a Subagent Process is terminated while its script is calling tools
- **THEN** the call in flight SHALL stop AND no further call SHALL run

### Requirement: No permission context means no tools

Where `run-code` is invoked without a turn that can authorise nested calls, including directly through the MCP server, the code SHALL run with no callable tools.

#### Scenario: Direct MCP call

- **WHEN** an MCP client calls `run-code` with code that uses `tools`
- **THEN** the tool call inside the script SHALL fail AND no tool SHALL run

### Requirement: Nested calls can ask for approval

When a nested call is left undecided on a turn that can prompt, the user SHALL be asked with the nested tool's own name and arguments. Approvals within one run SHALL be asked one at a time. A call that needs no approval SHALL NOT wait for one that does.

#### Scenario: User approves

- **WHEN** the user allows a nested `web-fetch` once
- **THEN** that call SHALL run and the script SHALL continue from it

#### Scenario: User rejects

- **WHEN** the user rejects a nested call
- **THEN** the script SHALL receive an exception AND the tool SHALL NOT run

#### Scenario: An always answer settles queued calls

- **WHEN** several calls await approval and the user answers "allow always" or "reject always" to the first with a rule that matches the others
- **THEN** the others SHALL run or be refused without a further prompt

### Requirement: A refusal is not asked about again

Within one turn, across all its runs, a call from code that the user rejected or let expire SHALL be refused without a prompt when the same tool is called with the same arguments again. After 3 such refusals, every further call from code that no rule decides SHALL be refused without a prompt. Calls that the rules allow SHALL still run. Calls the model makes itself are not affected.

#### Scenario: Script retries a rejected call

- **WHEN** the user rejects a nested call and the script makes the same call again
- **THEN** the call SHALL fail without a new prompt

#### Scenario: Script keeps asking

- **WHEN** the user has refused 3 calls of a turn and a script makes a fourth call that no rule decides
- **THEN** the call SHALL fail without a prompt

#### Scenario: Script is run again

- **WHEN** the user rejects a nested call and the model runs code that makes the same call again in that turn
- **THEN** the call SHALL fail without a new prompt

### Requirement: A question given up ends the asking

Once a question put to a person is given up unanswered, because the script gave up its call or the run ended, every further call from code in that turn that no rule decides SHALL be refused without a prompt, with a reason that says so. A call given up before its question was shown SHALL NOT count. Calls that the rules allow SHALL still run, and the next turn SHALL ask again.

#### Scenario: Script times out a call and retries

- **WHEN** a script gives up a call whose question is on screen and makes another call that no rule decides
- **THEN** the call SHALL fail without a prompt

#### Scenario: Queued call given up

- **WHEN** a script gives up a call that still waits behind another question
- **THEN** later calls SHALL still be asked about

### Requirement: The description names the callable tools

The `run-code` description SHALL list the Python names that the turn's code can call, and no text that a tool supplies. It SHALL leave out tools the turn's rules refuse whatever the arguments. A name over 64 characters SHALL be left out. The description SHALL be at most 1024 characters, and say how many names it left out.

#### Scenario: An overlong name

- **WHEN** a connected server offers a tool whose name is over 64 characters
- **THEN** the description SHALL NOT list it AND SHALL count it as left out

#### Scenario: A denied tool

- **WHEN** a deny rule matches every call of a tool
- **THEN** its name SHALL NOT be listed

### Requirement: A pending approval ends with its call

When the turn is stopped or the run ends, a pending nested approval SHALL resolve as `cancelled` at once. A later answer SHALL be refused and SHALL save no rule. On Unix, a terminal SHALL give up its question too. For every call, it SHALL discard input until no whole line has come in for 700 ms, and SHALL approve only the word `yes`.

#### Scenario: Turn stopped during an approval

- **WHEN** the user stops a turn whose run waits for approval
- **THEN** the interaction SHALL resolve as `cancelled` AND the tool SHALL NOT run

#### Scenario: Answer typed ahead or too soon

- **WHEN** "yes" is typed or pasted at a terminal before a question is printed, or less than 700 ms after it or after another line
- **THEN** it SHALL NOT answer that question, AND an answer piped to standard input SHALL still be read

#### Scenario: Something other than yes

- **WHEN** a terminal asks and reads an empty line or "y"
- **THEN** it SHALL ask again, AND any other text but "yes" SHALL refuse the call

### Requirement: Waiting for approval does not use the time limit

Time in which only a user's answer can move the run on SHALL NOT count towards the run's active time limit. Time the script computes, sleeps with no approval pending, or has a tool running SHALL count, whatever else is waiting. The approval's own expiry SHALL still apply.

#### Scenario: Slow answer

- **WHEN** the user approves after a wait longer than the active time limit
- **THEN** the script SHALL continue

#### Scenario: Computing while a prompt is open

- **WHEN** a script leaves a call awaiting approval and keeps computing
- **THEN** the active time limit SHALL stop the run

### Requirement: A run has a total time limit

A run SHALL be stopped once its total time, waits included, passes `code_max_total_secs`. The error result SHALL name that setting, and an approval still open SHALL resolve as `cancelled`.

#### Scenario: Nobody answers

- **WHEN** a run's total time limit passes while it waits for an approval
- **THEN** the run SHALL stop AND the tool SHALL NOT run

### Requirement: Calls awaiting approval hold up no other call

A call awaiting approval SHALL NOT count among the calls of a run that execute at once. No more than eight tools of one run SHALL execute at once, however many one answer settles.

#### Scenario: More undecided calls than may run at once

- **WHEN** a script makes nine calls that need approval and one that does not
- **THEN** all nine SHALL await approval AND the other call SHALL run

### Requirement: Waiting for approval frees the run slot

A run that waits for a user's answer SHALL NOT occupy one of the slots for running code. It SHALL take a slot again before it continues.

#### Scenario: All slots waiting

- **WHEN** every running script is waiting for an approval
- **THEN** a new `run-code` call SHALL be able to start

### Requirement: Nested calls are limited

Each run SHALL have a maximum number of nested tool calls. A call above it SHALL raise an exception and SHALL NOT run the tool.

#### Scenario: Call in a loop

- **WHEN** a script makes more calls than the limit
- **THEN** the calls above the limit SHALL NOT run

### Requirement: A run that keeps calling is stopped

Each run SHALL have a maximum number of tool requests, ten times the maximum number of nested tool calls and at least 1,000. Refused and cancelled requests SHALL count. A request above it SHALL stop the run with an error result that names `code_max_tool_calls`.

#### Scenario: Refused calls in a loop

- **WHEN** a script keeps making calls that are refused or cancelled
- **THEN** the run SHALL stop once it makes one request more than the maximum

### Requirement: Tool failures are Python exceptions

A nested call whose tool reports an error SHALL raise an exception carrying the tool's error text. A denial SHALL raise a distinct exception type so a script can tell the two apart.

#### Scenario: Tool error is caught

- **WHEN** a nested tool fails and the script catches the exception
- **THEN** the script SHALL continue AND the run SHALL be able to succeed

### Requirement: Nested calls are audited

Each nested call SHALL emit the same permission audit event and tool metrics as a direct call, in a trace span under the `run-code` call. The result SHALL record each nested call's tool name, status and duration for clients, including a call that was cancelled while running, and also when the outer tool fails. It SHALL NOT record arguments or results there.

#### Scenario: Review a run

- **WHEN** a script makes one allowed and one denied call
- **THEN** the recorded calls SHALL list both with their status

#### Scenario: Call cancelled while running

- **WHEN** the outer call ends while a nested call runs
- **THEN** the recorded calls SHALL list that call as cancelled

#### Scenario: Script gives up a running call

- **WHEN** a script cancels a call whose tool runs and goes on working
- **THEN** the recorded duration SHALL end when the call was cancelled AND the tool metrics SHALL count the call as cancelled

### Requirement: Nested calls have the effects of direct calls

A nested call that ran SHALL count towards the active skill's execution log and reach `tool.result` webhooks as a direct call does. Files it attaches SHALL reach the turn.

#### Scenario: Subscribed webhook

- **WHEN** a webhook subscribes to `tool.result` and a script calls a tool
- **THEN** the webhook SHALL receive that call's tool name, status and observation, the observation cut to 16 KiB

#### Scenario: Slow webhook endpoint

- **WHEN** a script makes many calls and a subscribed endpoint is slow to answer
- **THEN** the `run-code` result SHALL wait at most 10 s for their deliveries AND the remaining deliveries SHALL continue in the background

### Requirement: Nested attachments reach the user

Attachments produced by a nested tool call SHALL be delivered with the `run-code` result. One run SHALL keep at most 25 MB of them in total.

#### Scenario: Nested tool returns an image

- **WHEN** a nested MCP tool returns an image
- **THEN** the image SHALL be delivered as an attachment of the turn

#### Scenario: More attachments than a run keeps

- **WHEN** the nested calls of a run attach more than 25 MB
- **THEN** each file that no longer fits SHALL be dropped AND the `run-code` result SHALL say how many were dropped
