## Why

The HTML report says how many different interpretations the verdicts rest on. The JSON report lists
them under each rule set but has no count, so a program has to leave out the repeated ones itself
([issue 600](https://github.com/martinfrancois/seizurecheck/issues/600)).

## What Changes

- The JSON report has `interpretation_count`, the number the HTML report prints.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the count of the interpretations.

## Impact

`crates/seizurecheck-report`: the model, the schema, the page and their tests. No verdict changes.
