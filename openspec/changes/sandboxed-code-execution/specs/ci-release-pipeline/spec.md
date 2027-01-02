# Spec Delta

## ADDED Requirements

### Requirement: Released binaries include a working sandbox runtime

Every released server binary, container image and macOS app SHALL embed the Python and shell sandbox runtimes built for its architecture. The pipeline SHALL fail when either is missing, or when a built artifact cannot run a Python script and a shell pipeline on a platform the pipeline can execute.

#### Scenario: Missing runtime

- **WHEN** a release build runs without the runtime artifact
- **THEN** the build SHALL fail instead of producing a binary without `run-code` or `run-shell`

#### Scenario: Smoke test

- **WHEN** a release binary has been built on a runner of its own architecture
- **THEN** the pipeline SHALL run a sandboxed Python script and a shell pipeline with it before publishing

#### Scenario: Signed macOS app

- **WHEN** the macOS app has been signed with the hardened runtime
- **THEN** its embedded server binary SHALL run a sandboxed script before notarization

### Requirement: Sandbox runtimes run on baseline processors

A released runtime SHALL NOT depend on processor features of the build machine.

#### Scenario: Older x86-64 processor

- **WHEN** an x86-64 release runs on a processor without AVX2
- **THEN** sandboxed code SHALL run

### Requirement: Runtime build inputs are verified

The pipeline SHALL verify every downloaded runtime build input, including each shell command, against a checksum committed to the repository. Every released binary SHALL carry the licence texts of every bundled shell command and of what the Python runtime holds, and `assistant sandbox notices` SHALL print them.

#### Scenario: Checksum mismatch

- **WHEN** a downloaded build tool does not match its committed checksum
- **THEN** the build SHALL fail before running it

#### Scenario: Licence texts

- **WHEN** `assistant sandbox notices` runs on a release binary with a bundled `jq`
- **THEN** its output SHALL contain the licence of `jq`
