# Spec Delta

## Purpose

Lets a Persona run Python it wrote, on any kind of turn, without giving that code access to the host.

## ADDED Requirements

### Requirement: Personas can run Python code

The system SHALL offer a `run-code` tool that takes Python source in a required `code` parameter and runs it with the Python standard library available. The source SHALL be able to use top-level `await`.

#### Scenario: Compute a value

- **WHEN** `run-code` is called with `print(sum(range(10)))`
- **THEN** the tool result SHALL be successful AND SHALL contain `45`

#### Scenario: Missing code

- **WHEN** `run-code` is called without `code`
- **THEN** the tool SHALL return an error result naming the missing parameter

#### Scenario: Named time zones

- **WHEN** the code converts a time with `zoneinfo.ZoneInfo("Europe/Berlin")`
- **THEN** the conversion SHALL succeed on every supported platform

### Requirement: Sandboxed code has no ambient host access

By default, sandboxed code SHALL NOT be able to read or write host files, open network connections, start processes, or read the server's environment variables. Only the `sandbox-files` and `sandbox-network` capabilities SHALL add access. Nothing SHALL allow host processes or the server's environment. A script MAY write to in-memory scratch folders, which SHALL be bounded and empty at the start of each run. A run SHALL hold only a bounded number of host files open.

#### Scenario: Host file

- **WHEN** the code opens `/etc/passwd` or a file in the Persona workspace
- **THEN** the open SHALL fail inside the script

#### Scenario: Network

- **WHEN** the code requests an HTTP URL or opens a socket, including to loopback
- **THEN** the request SHALL fail AND no connection SHALL reach the destination

#### Scenario: Environment

- **WHEN** a secret is set in the server's environment and the code prints `os.environ`
- **THEN** the output SHALL NOT contain the secret's name or value

#### Scenario: Subprocess

- **WHEN** the code starts a subprocess
- **THEN** the start SHALL fail inside the script

### Requirement: Runs are isolated from each other

Each `run-code` call SHALL start from a clean interpreter. State from one run SHALL NOT be visible to any other run, whatever its conversation, space or organization.

#### Scenario: Variable does not survive

- **WHEN** one call sets a global variable and a later call reads it
- **THEN** the later call SHALL fail with a `NameError`

### Requirement: Runs are resource limited

Each run SHALL have limits on CPU work, memory, active time and total time. Reaching a limit SHALL stop the run and return an error result naming the limit. The server SHALL keep serving other turns while a run is busy.

#### Scenario: Endless loop

- **WHEN** the code is `while True: pass`
- **THEN** the run SHALL stop at the CPU limit AND the error SHALL name that limit

#### Scenario: Excess memory

- **WHEN** the code allocates more than the memory limit
- **THEN** the run SHALL fail AND the server process SHALL keep running

#### Scenario: Other work continues

- **WHEN** one run is in an endless loop
- **THEN** another conversation's turn SHALL make progress

### Requirement: Limits are configurable

An organization's settings SHALL be able to change the run limits under `[permissions.limits]`. An out-of-range value SHALL stop the configuration from loading with an error naming the key. The LLM SHALL NOT be able to raise a limit.

#### Scenario: Lower CPU limit

- **WHEN** the organization halves the CPU limit
- **THEN** later runs in its spaces SHALL stop at the lower limit

#### Scenario: Invalid value

- **WHEN** a limit is set to `0`
- **THEN** loading the configuration SHALL fail with an error naming that key

### Requirement: Concurrent runs are bounded

The server SHALL cap how many runs execute at once. A call above the cap SHALL wait for a slot, and a call still waiting when its queue time limit passes SHALL return an error result saying the sandbox is busy. Time spent waiting SHALL NOT count as active time. A separate cap SHALL bound all unfinished runs, including those waiting for approval.

#### Scenario: Above the cap

- **WHEN** more calls arrive than the cap allows
- **THEN** the extra calls SHALL start as slots become free

#### Scenario: Too many unfinished runs

- **WHEN** the cap on unfinished runs is reached
- **THEN** a new call SHALL return an error result saying the sandbox is busy

### Requirement: Results report output and failures

A result SHALL contain the script's stdout and stderr and its `result` variable as JSON when set. A script that raises SHALL return an error result with the Python traceback and any output produced before the failure. A script that takes the interpreter down SHALL return an error result, without its output. A `result` over 1 MB of JSON SHALL be reported as too large.

#### Scenario: Structured result

- **WHEN** the code sets `result = {"total": 3}`
- **THEN** the tool result SHALL contain `{"total": 3}` as JSON

#### Scenario: Exception after output

- **WHEN** the code prints `step 1` and then raises `ValueError("bad")`
- **THEN** the result SHALL be an error containing `step 1`, `ValueError` and `bad`

#### Scenario: Result is not JSON

- **WHEN** `result` holds a value that cannot be serialised as JSON
- **THEN** the tool result SHALL say so AND SHALL still contain the output

### Requirement: Output sent to the LLM is capped

Output above the configured cap SHALL be shortened before it reaches the LLM. The result SHALL state that output was dropped and give the original size.

#### Scenario: Long output

- **WHEN** the code prints more than the cap
- **THEN** the result SHALL be no longer than the cap plus the notice AND SHALL contain the notice

### Requirement: Runs stop with their turn

Cancelling a turn SHALL stop its run and free its slot within one second, and no further nested tool call SHALL start.

#### Scenario: User stops a turn

- **WHEN** a user stops a turn while its script is in an endless loop
- **THEN** the run SHALL end within one second AND its slot SHALL be available again

### Requirement: run-code is allowed by default

The permission pipeline SHALL allow `run-code` through a built-in allow rule, on turns that can prompt and on turns that cannot. Configured deny and ask rules SHALL still take precedence.

#### Scenario: Scheduled turn

- **WHEN** a scheduled turn with no configured rules calls `run-code`
- **THEN** the code SHALL run

#### Scenario: Owner turns it off

- **WHEN** the configuration contains `deny = ["run-code"]`
- **THEN** every `run-code` call SHALL be denied

### Requirement: The tool is offered only when it can run

When the sandbox runtime is missing or cannot load, the system SHALL NOT offer `run-code` and SHALL keep every other feature working. It SHALL log once per process why: a warning when the build has no runtime, an error with the reason when the runtime does not load.

#### Scenario: Build without a runtime

- **WHEN** a developer build embeds no sandbox runtime
- **THEN** the server SHALL start AND `run-code` SHALL be absent from the tool list

#### Scenario: Runtime that does not load

- **WHEN** the embedded runtime cannot be unpacked or loaded
- **THEN** the server SHALL start without `run-code` AND SHALL log one error with the reason

### Requirement: Runtime files stay inside the install root

Files the sandbox extracts SHALL be stored in the cache folder of the install root, readable and writable only by the server's user. They SHALL be verified against the shipped runtime before use and excluded from backups.

#### Scenario: Tampered runtime file

- **WHEN** the extracted runtime differs from the shipped one
- **THEN** the system SHALL replace it before running any code
