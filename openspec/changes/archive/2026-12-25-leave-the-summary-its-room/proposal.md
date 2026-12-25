# Proposal

## Why

[Issue 1004](https://github.com/martinfrancois/seizurecheck/issues/1004): the HTML report that nobody
asked for can take the last room of the disk that the summary goes to. The check then ends with exit
code 3 and no verdict.

## What Changes

- When the summary goes to a file whose disk has no room for it, the run removes the HTML report nobody
  asked for and writes the rest of the summary, which says that the report was removed.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement for a summary without room, and an exception in the scenario of
  standard output on a full disk and in the requirement on complete reports without a verdict.

## Impact

`command.rs`, `summary.rs` and the new `summary_file.rs` of `crates/seizurecheck-cli`.
