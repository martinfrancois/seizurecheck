# Proposal

## Why

[Issue 1052](https://github.com/martinfrancois/seizurecheck/issues/1052): from 8 threads on, the
command keeps the latest frames in memory, where there is room, and takes its detailed pattern reading
from them. No check ran it with that many threads, so a fault there gave wrong verdicts from version
0.3.0 to 0.7.0. When memory is short, the command goes back to the other way and says nothing.

## What Changes

- The command has an option that its help leaves out, `--count-frames-read-from-memory`. It says on
  standard error how many frames the detailed pattern reading took from memory.
- Tests check three drawn clips on 1 and on 12 threads, compare the reports, and fail when the run on
  12 threads read no frame from memory. One clip is in colour, which takes another way under all six rule
  sets.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement for the count.

## Impact

`replay.rs` and `parallel.rs` of `crates/seizurecheck-core`, `arguments.rs`, `run.rs` and
`command.rs` of `crates/seizurecheck-cli`, and `workload.rs` of `crates/seizurecheck-testgen`.
