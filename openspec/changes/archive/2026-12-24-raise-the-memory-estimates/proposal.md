# Proposal

## Why

[Issue 926](https://github.com/martinfrancois/seizurecheck/issues/926): the figures behind the
memory estimates are from 7 December 2026. Some clips now peak above an estimate, and the docs do
not say that the command takes more memory to go faster when it is free.

## What Changes

- The first estimate rises for ISO 9241-391, the Trace proposal and all six rule sets together, the
  second for ITU-R BT.1702-3 and WCAG 2.3.1.
- A file whose memory lies between the old and the new first estimate is refused where it started
  with a warning.
- The docs describe both passes and what 8 and 16 GB are enough for.
- No verdict and no report changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the scenarios of the two memory requirements take the new figures.

## Impact

`crates/seizurecheck-cli/src/memory.rs`, the memory that the footage check counts, and the budget of
the macOS footage check.
