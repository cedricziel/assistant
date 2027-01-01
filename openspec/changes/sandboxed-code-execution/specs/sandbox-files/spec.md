# Spec Delta

## Purpose

Lets sandboxed code work on workspace files that are too large or too many for the LLM's context, under the same rules as the file tools.

## ADDED Requirements

### Requirement: Runs can read named workspace files

`run-code` SHALL accept an optional `files` list of workspace paths and glob patterns. Each matching file SHALL be readable in the script under `/workspace` at its path relative to the workspace root. Files that were not named SHALL NOT be visible.

#### Scenario: Read a named file

- **WHEN** `files` contains `data/sales.csv` and the code opens `/workspace/data/sales.csv`
- **THEN** the code SHALL read the file's contents

#### Scenario: Unnamed file

- **WHEN** the workspace also contains `notes.md` and `files` does not match it
- **THEN** opening `/workspace/notes.md` SHALL fail

#### Scenario: No match

- **WHEN** an entry in `files` matches nothing
- **THEN** the tool SHALL return an error naming that entry AND SHALL NOT run the code

### Requirement: Every input file is authorised as a read

Before the run starts, each matched file SHALL be evaluated by the permission pipeline as a `file-read` of that path. If any file is not allowed, the code SHALL NOT run and the error SHALL name the file.

#### Scenario: Denied path

- **WHEN** a rule denies `file-read` on `<workspace>/private/**` and `files` contains `private/a.txt`
- **THEN** the run SHALL be refused with an error naming that file

#### Scenario: Outside the workspace

- **WHEN** an entry resolves, through `..` or a symlink, to a file outside the workspace roots
- **THEN** the run SHALL be refused

### Requirement: Inputs are copies

Changes a script makes under `/workspace` SHALL NOT change the original files. The script SHALL see each input as it was when the run started.

#### Scenario: Script overwrites an input

- **WHEN** the code tries to write to `/workspace/data/sales.csv`
- **THEN** the original file SHALL be unchanged

### Requirement: Scripts can write files back

Files a successful run leaves under `/output` SHALL be saved to the same relative paths in the workspace. Each SHALL be evaluated as a `file-write` of its destination before it is saved. The result SHALL list each file with its size and whether it was saved.

#### Scenario: Save a report

- **WHEN** the code writes `/output/reports/total.csv` and ends normally
- **THEN** `reports/total.csv` SHALL exist in the workspace AND the result SHALL list it

#### Scenario: Denied write

- **WHEN** a rule denies writing one of two output files
- **THEN** the other file SHALL be saved AND the result SHALL report the denial

#### Scenario: Failed run

- **WHEN** the code writes an output file and then raises an exception
- **THEN** no output file SHALL be saved

### Requirement: Saved files cannot escape the workspace

An output path that would resolve outside the workspace roots, including through an existing symlink in the workspace, SHALL be refused.

#### Scenario: Symlinked destination folder

- **WHEN** `reports` in the workspace is a symlink to a folder outside every root and the code writes `/output/reports/a.txt`
- **THEN** the file SHALL NOT be saved

### Requirement: File transfer is limited

Each run SHALL have limits on the number and total size of input files and of output files. Inputs above a limit SHALL refuse the run. Outputs above a limit SHALL NOT be saved, and the result SHALL say so.

#### Scenario: Script fills the disk

- **WHEN** the code writes more than the output limit
- **THEN** the write or the run SHALL fail AND host disk use SHALL stay within the limit

### Requirement: Staged files are removed

Copies made for a run SHALL be readable only by the server's user and SHALL be deleted when the run ends, including when it fails or is cancelled. Copies left by a crash SHALL be deleted at the next start.

#### Scenario: Cancelled run

- **WHEN** a run with input files is cancelled
- **THEN** its copies SHALL be deleted
