# Proposal

## Why

[Issue 1175](https://github.com/martinfrancois/seizurecheck/issues/1175): a video that starts in grey with
changes above 160 cd/m² could pass NHK/JBA and the Trace Center 2024 proposal although it fails both when
each is checked alone. It happened when all six rule sets were checked together, which is the default.

## What Changes

- The first batch compares the turning points with and without the limit of 160 cd/m² also where the
  picture rests.
- A video that passed only for this reason fails. In others the failures or the counts of transitions
  change to those of each rule set alone.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement on the same result alone and together gains a scenario for bright
  changes in a grey start.

## Impact

`flash::detection` and `analysis::batch_all6` in `crates/seizurecheck-core`. It can change a result of
NHK/JBA and Trace 2024 where all six rule sets are checked together. The analysis versions of both cover
this change, because no release has them yet.
