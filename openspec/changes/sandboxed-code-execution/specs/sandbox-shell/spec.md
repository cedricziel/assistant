# Spec Delta

## Purpose

Lets a Persona run shell pipelines over text and data, on any kind of turn, without starting host programs.

## ADDED Requirements

### Requirement: Personas can run shell scripts

The system SHALL offer a `run-shell` tool that takes a bash-compatible script in a required `command` parameter and runs it in the sandbox. It SHALL follow the requirements of `sandboxed-code-execution` for host access, isolation between runs, limits, concurrency, output caps, cancellation, and runtime files.

#### Scenario: Pipeline

- **WHEN** `run-shell` is called with `printf 'b\na\nb\n' | sort | uniq -c`
- **THEN** the result SHALL be successful AND SHALL contain the count of each line

#### Scenario: Missing command

- **WHEN** `run-shell` is called without `command`
- **THEN** the tool SHALL return an error result naming the missing parameter

#### Scenario: State does not survive

- **WHEN** one call sets a variable and writes `/tmp/a`
- **THEN** a later call SHALL see neither

### Requirement: Only bundled commands can run

Scripts SHALL be able to run only the shell's built-in commands and the commands shipped with the system. These SHALL include `grep`, `sed`, `awk`, `find`, `xargs`, `diff`, `jq`, `sort`, `uniq`, `cut`, `tr`, `head`, `tail` and `wc`. Host programs SHALL NOT be reachable, and no command SHALL be downloaded during a run.

#### Scenario: Host program

- **WHEN** a script runs `git status` or `/usr/bin/env`
- **THEN** that command SHALL fail with exit code 127 AND no host process SHALL start

#### Scenario: Host file

- **WHEN** a script runs `cat /etc/passwd`
- **THEN** the command SHALL fail

### Requirement: The LLM can tell run-shell from bash

The `run-shell` description SHALL list the available commands and say that host programs need the `bash` tool. When a run ends with exit code 127, the error result SHALL repeat this.

#### Scenario: Unknown command

- **WHEN** a script's last command is `cargo build`
- **THEN** the error result SHALL say that `cargo` is not available in the sandbox AND SHALL point to `bash`

### Requirement: Results report the exit code and stderr

A result SHALL contain stdout, stderr and the exit code. A non-zero exit code SHALL be an error result. Stderr SHALL be included even when the exit code is 0.

#### Scenario: Failing script

- **WHEN** a script prints `step 1` and then runs `exit 3`
- **THEN** the result SHALL be an error containing `step 1` and exit code 3

#### Scenario: Warning on success

- **WHEN** a command in the middle of a pipeline writes to stderr and the script exits 0
- **THEN** the successful result SHALL contain that stderr text

### Requirement: Limits cover the shell and its commands

The CPU limit SHALL cover the shell and every command it starts, together. Commands SHALL share one configurable memory limit, and `/tmp` SHALL have a size limit. When a command fails because of a memory limit, the result SHALL say so, whatever the exit code.

#### Scenario: Endless loop

- **WHEN** the script is `while true; do :; done`
- **THEN** the run SHALL stop at the CPU limit AND the error SHALL name that limit

#### Scenario: Hidden memory failure

- **WHEN** `sort` runs out of memory in the middle of a pipeline and the script exits 0
- **THEN** the result SHALL say that a command reached the memory limit

#### Scenario: Full temporary folder

- **WHEN** a script writes more to `/tmp` than its limit
- **THEN** the write SHALL fail AND host memory use SHALL stay within the limits

### Requirement: Shell scripts can use workspace files

`run-shell` SHALL accept `files` and save `/output` under the same rules as `run-code`. A run with a non-zero exit code SHALL count as failed, so none of its output files SHALL be saved.

#### Scenario: Filter a file

- **WHEN** `files` contains `data/sales.csv` and the script runs `grep 2026 /workspace/data/sales.csv > /output/2026.csv`
- **THEN** `2026.csv` SHALL be saved in the workspace after the `file-write` check

#### Scenario: Denied input

- **WHEN** a rule denies `file-read` on a file that `files` matches
- **THEN** the script SHALL NOT run

### Requirement: Shell scripts can call tools

Each tool callable from `run-code` SHALL be available as a command named `tools.<name>` that takes its parameters as `--name value` flags or as one `--json` object, and prints its result to stdout. Every call SHALL follow the requirements of `sandbox-tool-calls` for permissions, approvals, limits and audit.

#### Scenario: Tool in a pipeline

- **WHEN** a script runs `tools.file_read --path notes.md | grep TODO`
- **THEN** the `file-read` tool SHALL run through the permission pipeline AND only the matching lines SHALL reach the LLM

#### Scenario: Denied call

- **WHEN** a nested call is denied
- **THEN** the tool SHALL NOT run AND the command SHALL exit with code 126 and print the reason to stderr

#### Scenario: Failed call

- **WHEN** a nested tool reports an error
- **THEN** the command SHALL exit with code 1 and print the error text to stderr

### Requirement: run-shell has its own permission rules

The permission pipeline SHALL allow `run-shell` through a built-in allow rule, on turns that can prompt and on turns that cannot. Configured deny and ask rules for `run-shell` SHALL take precedence. Rules for `bash` SHALL NOT apply to `run-shell`, and rules for `run-shell` SHALL NOT apply to `bash`.

#### Scenario: Scheduled turn

- **WHEN** a scheduled turn with no configured rules calls `run-shell`
- **THEN** the script SHALL run

#### Scenario: Owner allows run-shell only

- **WHEN** the configuration allows `run-shell` and an unattended turn calls `bash`
- **THEN** the `bash` call SHALL be evaluated as before

### Requirement: run-shell is offered only when it can run

When the shell runtime is missing or cannot load, the system SHALL NOT offer `run-shell`, SHALL log one warning with the reason, and SHALL keep `run-code` working.

#### Scenario: Only the Python runtime is present

- **WHEN** a build embeds the Python runtime and not the shell runtime
- **THEN** `run-code` SHALL be offered AND `run-shell` SHALL be absent
