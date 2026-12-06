# Spec Delta

## Purpose

What the `seizurecheck` command accepts, what it prints, and which exit code it returns, so that a
person or a script can rely on the result of a run.

## ADDED Requirements

### Requirement: Version report

The command SHALL print its name and its tool version, separated by one space and followed by a
line feed, to standard output and exit with code 0 when it is called with `--version` as its only
argument. It SHALL print nothing to standard error in that case.

#### Scenario: Version is requested

- **WHEN** a user runs `seizurecheck --version`
- **THEN** standard output is `seizurecheck <version>` followed by a line feed, where `<version>` is
  the tool version
- **AND** standard error is empty
- **AND** the exit code is 0

### Requirement: No verdict before analysis exists

Until analysis is implemented, the command SHALL treat every invocation other than the version
report as a run that could not analyse anything: it SHALL exit with code 2, print nothing to
standard output, and say on standard error that analysis is not implemented yet. It SHALL NOT
exit with code 0 or 1, the codes that stand for a pass and a fail.

#### Scenario: A video file is named

- **WHEN** a user runs `seizurecheck video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error contains "analysis is not implemented yet"

#### Scenario: No argument is given

- **WHEN** a user runs `seizurecheck` without arguments
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error contains "analysis is not implemented yet"

#### Scenario: The version flag comes with another argument

- **WHEN** a user runs `seizurecheck --version video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error contains "analysis is not implemented yet"
