# Proposal

## Why

In [issue 1126](https://github.com/martinfrancois/seizurecheck/issues/1126), the NHK/JBA chart
shows a pass with a warning at 8 luminance transitions in one second. The note below it says
the rule set fails above its limit line, even though the line at 6 starts the relaxed tier.

## What Changes

Keep the vertical scale below each count chart. Let the legend explain each line.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report` explains when a count starts a relaxed tier without calling it a failure.

## Impact

Only the HTML report and its checked-in example change. Verdicts and the JSON report stay the same.
