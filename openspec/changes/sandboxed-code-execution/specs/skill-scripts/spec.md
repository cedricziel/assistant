# Spec Delta

## Purpose

Lets a skill ship Python scripts that run in the sandbox, so skills can bring tested code instead of asking the LLM to rewrite it or run it through `bash`.

## ADDED Requirements

### Requirement: Personas can run scripts bundled with skills

The system SHALL offer a `run-skill-script` tool that takes a skill name, the path of a Python file in that skill's `scripts/` folder, and optional string arguments available as `sys.argv`. It SHALL use the same isolation, limits and results as `run-code`.

#### Scenario: Run with arguments

- **WHEN** a skill's `scripts/convert.py` is run with arguments `["a", "b"]`
- **THEN** the script SHALL see them in `sys.argv[1:]` AND its output SHALL be returned

#### Scenario: Skill not available

- **WHEN** the skill does not exist or the Persona has no access to it
- **THEN** the tool SHALL return an error AND SHALL NOT run anything

#### Scenario: Not a Python script

- **WHEN** the named script is not a `.py` file
- **THEN** the tool SHALL return an error saying only Python scripts are supported

### Requirement: Scripts see only their own skill

The script SHALL be able to read its skill's files under `/skill` and import Python modules from its `scripts/` folder. It SHALL NOT be able to change them or read other skills. A path that leaves the `scripts/` folder SHALL be refused.

#### Scenario: Read a reference file

- **WHEN** the script opens `/skill/references/table.json`
- **THEN** it SHALL read the skill's file

#### Scenario: Path traversal

- **WHEN** the script path is `../../other/scripts/x.py`
- **THEN** the tool SHALL refuse it

### Requirement: Skill scripts can use workspace files

`run-skill-script` SHALL accept `files` and save `/output` under the same rules as `run-code`.

#### Scenario: Convert a file

- **WHEN** a script reads a named input and writes `/output/out.json`
- **THEN** `out.json` SHALL be saved to the workspace after the write is authorised

### Requirement: Scripts of local skills are allowed by default

Running a script of a built-in, user, project or installed skill SHALL be allowed by a built-in rule on every turn type. Rules SHALL be able to match on `<skill>/<script>`.

#### Scenario: Scheduled turn

- **WHEN** a scheduled turn runs a local skill's script with no configured rules
- **THEN** the script SHALL run

#### Scenario: Deny one skill

- **WHEN** the configuration contains `deny = ["run-skill-script(convert/*)"]`
- **THEN** every script of `convert` SHALL be denied AND other skills' scripts SHALL still run

### Requirement: A skill's allowed-tools limits its scripts

When a local skill declares `allowed-tools`, its scripts SHALL be able to call only tools in that list that are also callable from code in the current turn. The list SHALL NOT grant permission for any call.

#### Scenario: Undeclared tool

- **WHEN** a skill declares only `web-search` and its script calls `file-read`
- **THEN** the call SHALL fail AND `file-read` SHALL NOT run
