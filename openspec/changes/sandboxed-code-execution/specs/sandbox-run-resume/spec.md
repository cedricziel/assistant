# Spec Delta

## Purpose

Lets the LLM fix a failed script and run it again without repeating tool calls that already completed.

## ADDED Requirements

### Requirement: Failed runs can be resumed

When a run ends in an error after at least one nested call completed, its result SHALL contain a run id and say that the run can be resumed. `run-code` SHALL accept that id as `resume_from` together with new code.

#### Scenario: Fix a late error

- **WHEN** a script completes three calls and then raises an exception, and a corrected script resumes it with the same three calls
- **THEN** the three tools SHALL NOT run again AND the script SHALL get the recorded results

#### Scenario: Unknown id

- **WHEN** `resume_from` names a run that does not exist or has expired
- **THEN** the tool SHALL return an error AND SHALL NOT run the code

### Requirement: Recorded calls match on tool and arguments

A call in a resumed run SHALL receive a recorded result only when its tool name and arguments equal those of a recorded call. Each recorded call SHALL be used at most once, in recorded order. Failed and denied calls SHALL NOT be recorded.

#### Scenario: Changed argument

- **WHEN** the corrected script calls a tool with a different argument
- **THEN** that call SHALL run live through the permission pipeline

#### Scenario: Denied call is retried

- **WHEN** a call was denied in the first run and the resumed script makes it again
- **THEN** it SHALL be evaluated again

### Requirement: Stale reads are not reused after new work

Once a resumed run makes a live call, recorded results of read-only tools SHALL NOT be used for the rest of that run. Recorded results of tools that change state, or that do not say whether they do, SHALL still be used.

#### Scenario: Write before read

- **WHEN** the corrected script first writes a file live and then reads it, and the read was recorded earlier
- **THEN** the read SHALL run live

#### Scenario: State change is not repeated

- **WHEN** the corrected script makes a live call and then repeats a recorded call to a tool that changes state
- **THEN** that tool SHALL NOT run again

### Requirement: Only the same conversation can resume a run

A run SHALL be resumable only from the same conversation, Persona and user. Any other request SHALL get the same error as for an unknown id.

#### Scenario: Another user

- **WHEN** another member of the space uses the run id
- **THEN** the tool SHALL return the unknown run error

### Requirement: Runs with untracked effects cannot be resumed

A run that sent a direct network request SHALL NOT be resumable, because that request cannot be replayed. Its error result SHALL say so.

#### Scenario: Direct request before the failure

- **WHEN** a script sends a request to a listed host and then fails
- **THEN** the result SHALL NOT offer a run id to resume

### Requirement: Recorded results are short-lived and bounded

Recorded calls SHALL be deleted when a resumed run succeeds, after 24 hours, or with their conversation, whichever comes first. A run whose recorded results exceed the size limit SHALL NOT be resumable.

#### Scenario: Conversation deleted

- **WHEN** a conversation with a resumable run is deleted
- **THEN** its recorded calls SHALL be deleted

#### Scenario: Server restart

- **WHEN** the server restarts within 24 hours of the failure
- **THEN** the run SHALL still be resumable
