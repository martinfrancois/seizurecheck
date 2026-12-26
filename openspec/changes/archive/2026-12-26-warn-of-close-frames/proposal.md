# Proposal

## Why

[Issue 1090](https://github.com/martinfrancois/seizurecheck/issues/1090): under all six rule sets a
video with one uneven frame time can need more memory than the second estimate, 7% in the clips measured.
The command gives no warning then, and the system can end the run with no message.

## What Changes

- When two frames come so close together that ISO 9241-391 can merge their flashes, it stops reading the
  count of another rule set. The command warns at that moment if the memory for a count of its own isn't
  there.
- The second estimate rises for ITU-R BT.1702-3, WCAG 2.3.1, ISO 9241-391 and the Trace proposal alone,
  because the program built from source came close to it or over it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement for the later warning. The one about ProRes on several threads says
  that this warning counts their pictures.

## Impact

`memory.rs` and `run.rs` of `crates/seizurecheck-cli`, and `counting.rs`, `parallel.rs` and `rule_set.rs`
of `crates/seizurecheck-core`.
