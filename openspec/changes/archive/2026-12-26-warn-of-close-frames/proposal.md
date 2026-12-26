# Proposal

## Why

[Issue 1090](https://github.com/martinfrancois/seizurecheck/issues/1090): under all six rule sets a
video with one uneven frame time can need up to a fifth more memory than the second estimate. The command gives
no warning then, and the system can end the run with no message.

## What Changes

- When two frames come so close together that ISO 9241-391 or the Trace proposal can merge their
  flashes, the command warns at that moment if the memory they take isn't there.
- A video that states 65 frames per second or more has only such frames, so its second estimate counts
  that memory from the start.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement for the later warning, and the second estimate from 65 to 80 frames
  per second.

## Impact

`memory.rs` and `run.rs` of `crates/seizurecheck-cli`, and `rule_set.rs` of `crates/seizurecheck-core`.
