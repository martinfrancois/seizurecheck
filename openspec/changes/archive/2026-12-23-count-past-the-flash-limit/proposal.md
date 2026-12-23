# Proposal

## Why

[Issue 431](https://github.com/martinfrancois/seizurecheck/issues/431): every flash failure says
"7+ transitions a second (max 6)", at four flashes a second as at twelve. A person who repairs the
passage cannot tell whether one flash too many is in it or ten.

## What Changes

- A flash failure gives the highest number of transitions within one second that enough pixels saw
  while it lasted. The JSON report, the HTML report, its count chart and the summary show it.
- `lower_bound` is true only where the real number can be higher.
- The schema of the JSON report stays as it is.
- The two memory estimates rise, and the one for flashing video rises faster with the frame rate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: a failure holds its highest count.
- `report`: a count is a lower bound only where the analysis can have missed transitions.
- `command-line`: the summary gives the highest count, and the memory estimates are higher.

## Impact

No verdict changes. Frames with a count at or near the limit take longer to analyse.
