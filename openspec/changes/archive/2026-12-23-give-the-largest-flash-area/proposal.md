# Proposal

## Why

[Issue 448](https://github.com/martinfrancois/seizurecheck/issues/448): a video that passes with a
flash over 24% of the frame gets the same report as a video without a flash.

## What Changes

- **BREAKING** for readers that refuse unknown fields: each rule set of the JSON report has
  `largest_flash_areas`, schema version 4.0. It is null for a rule set that
  does not measure the area.
- The HTML report gives the same area in a sentence, and the summary in a row where the rule set
  passes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: a result gives the largest flash area that stayed within the area limit.
- `report`: the reports give it with its time and its limit.
- `command-line`: the summary gives it for a pass.

## Impact

No verdict changes. The analysis keeps one number and one time per kind of flash.
