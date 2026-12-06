# Proposal

## Why

The specs of the six rule sets state analysis versions that the code has since passed, and each
raise would have to change them again. ITU-R BT.1702-3 and ISO 9241-391 say 5, the NHK/JBA
guideline, WCAG 2.3.1 and the Trace proposal say 3, and Ofcom's spec ends its list of versions at
5, while `crates/seizurecheck-core/tests/rule_set.rs` pins higher numbers for all six.

Issue:
[The rule-set specs state analysis versions the code has passed](https://github.com/martinfrancois/seizurecheck/issues/109).

## What Changes

- Each of the six rule-set specs states the rule of ADR 0032, that the analysis version goes up
  with every change that could alter a verdict, and leaves the current number to
  `crates/seizurecheck-core/tests/rule_set.rs`. The scenario of the current version names that pin
  instead of a number. The scenarios of earlier versions stay: what those versions did does not
  change.
- `docs/agents/testing.md` says that specs leave the number to that test, as tests other than it
  already do.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `itu-r-bt1702`, `ofcom-annex-1`, `iso-9241-391`, `nhk-jba-guideline`, `wcag-2-3-1`,
  `trace-2024-proposal`: the requirement that names the rule set's analysis version.

## Impact

The six specs and `docs/agents/testing.md`. No code, no result and no analysis version changes.
