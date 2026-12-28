# Proposal

## Why

[Issue 1177](https://github.com/martinfrancois/seizurecheck/issues/1177): ITU-R BT.1702-3 passed
stripes in a picture over 16,383 pixels wide when it was checked together with NHK/JBA in batches,
and failed them alone.

## What Changes

- Once an edge counts for NHK/JBA only, the scan looks at each sample that follows for both rules.
- Such stripes fail ITU-R BT.1702-3 in every way of analysing them.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: the requirement on the same result alone and together gains a scenario for
  stripes whose edges go over a level between light and dark.

## Impact

`pattern::scan_fast` in `crates/seizurecheck-core`. It can change results of ITU-R BT.1702-3 where it
was checked together with NHK/JBA. Its analysis version covers this change, because no release has
it yet.
