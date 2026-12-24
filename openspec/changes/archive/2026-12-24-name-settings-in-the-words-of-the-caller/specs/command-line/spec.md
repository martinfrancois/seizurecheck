# Command line

## ADDED Requirements

### Requirement: The library names settings and the command names options

A reason for no verdict that the library gives SHALL name no option of the command. The command SHALL print its own
name before each reason, and SHALL name `--memory` for a memory limit that is too low, `--rule-set` where fewer rule
sets need less memory, and `--from and --to` where the two make no range or the file can't place a timecode or a frame
number. Any other reason, such as a range after the end of the file, SHALL be the same in both.

#### Scenario: Too little memory in the command

- **WHEN** a user runs `seizurecheck --memory 1MB` on a video
- **THEN** standard error starts with `seizurecheck: ` and says that `--memory` allows 0.0 GB

#### Scenario: A reversed time range in the command

- **WHEN** a user runs `seizurecheck --from 3 --to 2.9` on a video
- **THEN** standard error says "seizurecheck: --from and --to: the time range ends before it starts"

#### Scenario: Too little memory in a front end

- **WHEN** a program checks the same video through the library with a limit of 1,000,000 bytes
- **THEN** the reason starts with the path of the file and says that the memory limit allows 0.0 GB
