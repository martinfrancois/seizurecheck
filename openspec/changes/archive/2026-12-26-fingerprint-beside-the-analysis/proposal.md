# Proposal

## Why

[Issue 1009](https://github.com/martinfrancois/seizurecheck/issues/1009): the whole file is read
for its fingerprint on one thread before the analysis starts, and again at the end. For a film of
4.6 GB that is about 10 seconds each time.

## What Changes

- The blocks of the file are hashed first, on several threads, and the fingerprint is taken beside
  the analysis. At the end the blocks are hashed again.
- A file that changes during the check still gives exit code 3 and no verdict, wherever the change
  falls.
- With one or two threads, for a short file and for one larger than half of the available memory,
  the order stays as it was.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the requirement about the fingerprint says which bytes it covers and what a
  changed file does.

## Impact

A new module `fingerprint.rs` in `crates/seizurecheck-cli`, which takes over this part of `run.rs`.
The reports and the verdicts stay the same.
