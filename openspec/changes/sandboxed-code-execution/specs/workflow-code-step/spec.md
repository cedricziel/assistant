# Spec Delta

## Purpose

Lets a workflow transform data and make decisions between steps with Python, without spending an LLM turn.

## ADDED Requirements

### Requirement: Workflows have a code action

A workflow action node of type `code` SHALL run its `code` configuration in the sandbox, with the same isolation and limits as `run-code`. Saving a graph with an empty or missing `code` SHALL fail validation with an error naming the node.

#### Scenario: Run a code step

- **WHEN** a run reaches a `code` node that ends normally
- **THEN** the step SHALL take the `success` edge AND record its output

#### Scenario: Script fails

- **WHEN** the code raises an exception or reaches a limit
- **THEN** the step SHALL take the `failure` edge AND record the error

#### Scenario: Empty code

- **WHEN** a workflow with an empty `code` node is saved
- **THEN** the request SHALL fail with `400` and an error naming the node

### Requirement: Code steps receive earlier results

The code SHALL be able to read the run's trigger payload as `trigger` and the outputs of completed steps as `steps`, keyed by node id. Both SHALL reach the script as data: no value in them SHALL be able to change the code. A step that recorded output SHALL appear whichever edge it took. A node visited more than once SHALL provide its latest output: each visit replaces the earlier output, and a visit that records no output SHALL remove it.

#### Scenario: Use an HTTP response

- **WHEN** an `http_request` node `fetch` has completed and the code reads `steps["fetch"]`
- **THEN** it SHALL get that step's recorded output

#### Scenario: Revisit without output

- **WHEN** node `fetch` recorded output on its first visit and failed without output on its second
- **THEN** `steps` SHALL have no `fetch` entry

### Requirement: Code steps produce output for later steps

The JSON value of the `result` variable SHALL become the step's output and SHALL be available to later code steps. A step that does not set `result` SHALL record no output. A `result` that is not JSON, or whose JSON is longer than `code_max_output_chars` characters, SHALL fail the step.

#### Scenario: Chain two code steps

- **WHEN** node `a` sets `result = {"n": 1}` and node `b` reads `steps["a"]["n"]`
- **THEN** node `b` SHALL get `1`

### Requirement: Code steps act for the space, not a user

Tool calls from a code step SHALL be evaluated by the permission pipeline as a turn that cannot prompt, using the organization's rules only. No user's saved rules SHALL apply. Undecided calls SHALL be denied.

#### Scenario: Author's saved rule

- **WHEN** the workflow's author has a saved allow rule for a tool and the organization has none
- **THEN** the code step's call to that tool SHALL be denied

### Requirement: Code steps call the space's tools

A code step's code SHALL be able to call the tools that code can call, of the step's own organization and space, and no personal tools. Confinement, limits and `code_max_tool_calls` SHALL apply as in a turn. No call SHALL wait for a person.

#### Scenario: Organization allows a tool

- **WHEN** an organization rule allows a call and the step's code makes it
- **THEN** the tool SHALL run AND the code SHALL get its reply

#### Scenario: Another space

- **WHEN** a code step calls a tool that only another organization or space has
- **THEN** no tool SHALL run

### Requirement: Code step calls are recorded

The step's note SHALL list each call with its tool, status and duration, without arguments or results. It SHALL NOT change the step's output, and a code step SHALL write no conversation.

#### Scenario: A refused call

- **WHEN** the code makes a call that no rule allows
- **THEN** the note SHALL list it as `denied`

### Requirement: A stopped step ends its calls

A step that reaches a limit SHALL end the calls in flight. When a run is deleted or finished by someone else, the server SHALL end the step it is in, with its calls, and run no further step.

#### Scenario: Workflow deleted during a step

- **WHEN** a workflow is deleted while a code step runs
- **THEN** the code and its calls SHALL stop

### Requirement: Organization rules can turn code steps off

A code step SHALL run only when the permission pipeline allows a `run-code` call with the step's code, from a turn that cannot prompt and has no user. Otherwise the code SHALL NOT reach the sandbox and the step SHALL take the `failure` edge with a note naming the rule.

#### Scenario: Organization denies run-code

- **WHEN** the organization has `deny = ["run-code"]` and a run reaches a `code` node
- **THEN** the step SHALL fail with a note saying the organization's rules forbid running code

#### Scenario: Rule with an argument pattern

- **WHEN** a `deny` rule for `run-code` has a pattern that does not match the step's code
- **THEN** the step SHALL run

#### Scenario: Ask rule

- **WHEN** an `ask` rule matches the step's `run-code` call
- **THEN** the step SHALL fail, because a workflow cannot prompt

#### Scenario: Changed rule

- **WHEN** an organization's rule changes while the server runs
- **THEN** it SHALL apply to code steps after a restart, as it does to `run-code` in a turn

### Requirement: The workflow editor supports code steps

The workflow editor SHALL let users add and edit a code step on desktop and mobile, in a monospace multi-line field.

#### Scenario: Add a code step

- **WHEN** the user picks the code step from the palette, enters code and saves
- **THEN** the saved workflow SHALL contain a `code` node with that code

### Requirement: Code steps fail clearly without a runtime

When the sandbox is unavailable, a workflow with a `code` node SHALL still load and save. Reaching the node SHALL take the `failure` edge with a note saying the sandbox is unavailable.

#### Scenario: Server without a runtime

- **WHEN** a run reaches a `code` node on a server without the sandbox
- **THEN** the step SHALL fail with that note AND the run SHALL continue along the `failure` edge
