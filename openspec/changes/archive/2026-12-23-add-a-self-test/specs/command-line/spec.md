# Spec Delta

## ADDED Requirements

### Requirement: The self-test

When `--self-test` is its only argument, the command SHALL check the reference clips built into the
program, each under every rule set its source gives a verdict for, with the same program, decoder,
analysis and report as a file the user names. It SHALL use no network and write no report. See
ADR 0551.

#### Scenario: Without a network

- **WHEN** a user runs `seizurecheck --self-test` on a computer without a network
- **THEN** every case gives the expected verdict
- **AND** the working directory holds no new file

### Requirement: The result of the self-test

The self-test SHALL print to standard output how many of the cases gave the expected verdict, a case
being one clip under one rule set, and below it each case that gave another verdict and each clip
without one. It SHALL exit with code 0 when every case matches and with code 1 when one does not.

#### Scenario: Every case matches

- **WHEN** a user runs `seizurecheck --self-test` and every case gives the expected verdict
- **THEN** standard output is `Self-test: 72 of 72 cases gave the expected verdict.` followed by a
  line feed
- **AND** standard error is empty
- **AND** the exit code is 0

#### Scenario: A case gives another verdict

- **WHEN** a clip that passes a rule set in its source fails it
- **THEN** standard output names the clip, the rule set, the expected verdict and the verdict it got
- **AND** says that this copy does not give the reference verdicts on this machine
- **AND** the exit code is 1

### Requirement: The self-test takes no other argument

When `--self-test` comes with any other argument, the command SHALL check nothing, print nothing to
standard output, say on standard error that `--self-test` takes no other argument, and exit with
code 3.

#### Scenario: The self-test comes with a file

- **WHEN** a user runs `seizurecheck --self-test video.mp4`
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error says that `--self-test` takes no other argument

### Requirement: A self-test that could not finish

The self-test SHALL exit with code 3 when it has no directory for its clips, or when a clip could not
be written or checked to the end and no other case gave a wrong answer. It SHALL say why. A clip
that the program refuses SHALL count as a wrong answer, with exit code 1.

#### Scenario: No place for temporary files

- **WHEN** the directory for temporary files takes no file
- **THEN** standard error says that the self-test could not run, and why
- **AND** the exit code is 3

#### Scenario: Too little memory

- **WHEN** the check of a clip ends with exit code 3
- **THEN** standard output names the clip and gives the reason of that check
- **AND** the exit code is 3 when every other case gave the expected verdict

#### Scenario: A wrong verdict before a clip that could not be checked

- **WHEN** one clip gives another verdict and a later clip can't be written
- **THEN** standard output names both
- **AND** the exit code is 1

### Requirement: The cases of the self-test

Every rule set the command offers SHALL have a case that passes and one that fails. Each expected
verdict SHALL be the one that the Trace Center's list or seizurecheck's pattern set gives, and each
clip SHALL show the video that its source defines.

#### Scenario: A clip shows another picture than its source

- **WHEN** a frame of a clip in the repository differs from the rendered video of its source by more
  than the rounding of its colours
- **THEN** the tests fail and name the clip and the frame
