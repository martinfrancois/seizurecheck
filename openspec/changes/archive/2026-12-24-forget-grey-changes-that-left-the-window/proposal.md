# Proposal

## Why

[Issue 936](https://github.com/martinfrancois/seizurecheck/issues/936): a video that starts in
black and white, holds still for two to three seconds and then gets its first colour could count
changes that were more than a second old. In batches it could fail a rule set that it passes one
frame at a time.

## What Changes

- Changes in the grey part that have left the counting window no longer count after the first
  colour.
- A video that failed only for this reason passes. No video fails that passed before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement on the same result alone and together gains a scenario for a
  video with a grey start.

## Impact

`flash::counting` and `analysis::batch_all6` in `crates/seizurecheck-core`. It can change a result
of each rule set where all six are checked together. The analysis versions of these rule sets cover
this change, because no release has them yet.
