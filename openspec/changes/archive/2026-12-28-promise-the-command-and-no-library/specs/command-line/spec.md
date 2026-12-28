## RENAMED Requirements

- FROM: `### Requirement: The library names settings and the command names options`
- TO: `### Requirement: A reason names the option for memory, rule sets and the time range`

## MODIFIED Requirements

### Requirement: A reason names the option for memory, rule sets and the time range

The command SHALL print its own name before each reason for no verdict. It SHALL name `--memory` for a memory limit
that is too low, `--rule-set` where fewer rule sets need less memory, and `--from and --to` where the two make no range
or the file can't place a timecode or a frame number.

#### Scenario: Too little memory in the command

- **WHEN** a user runs `seizurecheck --memory 1MB` on a video
- **THEN** standard error starts with `seizurecheck: ` and says that `--memory` allows 0.0 GB

#### Scenario: A reversed time range in the command

- **WHEN** a user runs `seizurecheck --from 3 --to 2.9` on a video
- **THEN** standard error says "seizurecheck: --from and --to: the time range ends before it starts"
