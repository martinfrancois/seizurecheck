## Why

Three of the six identifiers of rule sets hold an edition and three do not. `wcag`, `ofcom` and
`WCAG-2-3-1` are refused, and `--standard` also selects the Trace proposal, which is no standard
([issue 583](https://github.com/martinfrancois/seizurecheck/issues/583)).

## What Changes

- **BREAKING**: the identifiers name the document and the rule: `itu-r-bt1702`, `ofcom`, `trace` and
  `nhk-jba` in place of `itu-r-bt1702-3`, `ofcom-annex-1`, `trace-2024` and `nhk-jba-2020`. The JSON
  report writes them too, so `schema_version` is 4.0.
- **BREAKING**: `--rule-set` replaces `--standard`.
- An identifier is read in upper and lower case.
- The refusal of an unknown identifier suggests the one it is close to. An empty identifier gets a
  message of its own.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the option, the identifiers and the refusals.
- `report`: the identifiers.

## Impact

`RuleSetId::as_str` in `crates/seizurecheck-core/src/rule_set.rs`,
`crates/seizurecheck-cli/src/arguments.rs`, the JSON Schema, the recorded results, `CONTEXT.md`, the
README and the guides, and ADR 0523, which narrows ADR 0106.
