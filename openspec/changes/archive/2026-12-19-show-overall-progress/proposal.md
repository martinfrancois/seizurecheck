## Why

On a two-hour film the terminal showed 99% for seven minutes while seizurecheck kept
reading the file. Someone who stops the command then loses the check.

## What changes

Show what the command is doing and estimate how much of the whole check it has finished.
Keep reports, verdicts and exit codes unchanged.

## Capabilities

### Modified capabilities

- `command-line` covers progress through the final write.

## Impact

Only a terminal on standard error sees progress.
