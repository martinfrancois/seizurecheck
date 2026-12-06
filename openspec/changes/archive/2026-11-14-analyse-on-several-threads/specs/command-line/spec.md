# Spec Delta

## ADDED Requirements

### Requirement: The number of analysis threads on request

The command SHALL take `--threads N`, with N a whole number above 0, and analyse each frame on N
threads. Without it, the command SHALL use one thread per processor the system lets it use. The
verdicts, the summary and the reports SHALL be the same for every N. A value that is not a whole
number above 0 SHALL end the run with exit code 2 before any file is read. See ADR 0125.

#### Scenario: One thread and three

- **WHEN** a user checks the same file with `--threads 1` and with `--threads 3`
- **THEN** both runs give the same exit code and the same JSON report

#### Scenario: Zero threads

- **WHEN** a user runs `seizurecheck --threads 0 video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty
