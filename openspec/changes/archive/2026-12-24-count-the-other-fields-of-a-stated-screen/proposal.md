# Proposal

## Why

[Issue 825](https://github.com/martinfrancois/seizurecheck/issues/825): on a stated screen WCAG 2.3.1
is measured in two 10 degree fields and the Trace proposal in three, and for a range of distances from
both ends. The memory estimates count one each, so an analysis can hold more than the estimate with
no warning.

## What Changes

- Both estimates count a rule set once for each field it measures under the viewing condition.
- A run with `--screen` and `--distance` is refused or warned about from a smaller picture on.
- The default viewing condition and `--shown-at` keep their estimates.
- No verdict and no report changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the estimate also depends on the viewing condition.

## Impact

`crates/seizurecheck-cli/src/memory.rs`, its callers in `run.rs`, and a method of `AreaLimit` in the
core that gives the other fields.
