# Proposal

## Why

[Issue 555](https://github.com/martinfrancois/seizurecheck/issues/555): the quarter of the screen that
the four broadcast rule sets allow was chosen for a small television. On a large or close screen a
flash well within it covers more of the view than the whole limit did there, and the report says
nothing.

## What Changes

- The four rule sets warn of a flash over the count limit and within the area limit that covers more
  than 0.006 sr of the view at the viewing condition.
- **BREAKING** for readers that refuse unknown fields or kinds: the JSON report has the warning kind
  `large_in_view` and the field `solid_angle` of a warning, schema version 4.0.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the warning and its limit.
- `report`: the solid angle in the reports.
- `command-line`: the warning in the summary.

## Impact

No verdict changes. The analysis finds the rectangle around the flash area on more frames.
