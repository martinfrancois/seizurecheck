# Proposal

## Why

[Issue 1063](https://github.com/martinfrancois/seizurecheck/issues/1063): the command checks patterns in its
faster way only with much more memory than the second estimate, so a computer with 8 GB never does at 1920 by
1080 under all six rule sets.

## What Changes

- With a little more memory than the second estimate, a small parallel pass checks patterns in the faster way
  and holds few frames at once. Verdicts, reports, exit codes and warnings stay the same.
- A ProRes file with enough memory for the small pass, but not for the pictures of several decoder threads on
  top, decodes on one thread, to keep the small pass. It decoded on several before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the requirement about ProRes on several threads names the faster way, and two of its
  scenarios apply only below the memory where that way starts. The one about two close frames also asks that
  the pictures fit beside the estimate for flashing video.

## Impact

`memory.rs` and `run.rs` of `crates/seizurecheck-cli`, and the options and batches of the analysis in
`crates/seizurecheck-core`.
