# Proposal

## Why

[Issue 998](https://github.com/martinfrancois/seizurecheck/issues/998): the pictures of the HTML
report wait on the disk of the report. On a disk without room for the pictures and the reports, a
check that gave its verdict in 0.6.0 ends with exit code 3.

## What Changes

- When a picture or a report can't be written, the pictures go into memory and give their room back,
  and the report is written again.
- When the memory has no room for them either, the HTML report has no still frames, and a warning says
  so.
- An HTML report that nobody asked for never takes the room of the JSON report.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement for a disk without room.

## Impact

`waiting.rs`, `stills.rs`, `run.rs`, `memory.rs` and `command.rs` of `crates/seizurecheck-cli`, the
way `crates/seizurecheck-report` reads a picture, and `ci/run`, which gives the tests a small file
system.
