# Proposal

## Why

[Issue 851](https://github.com/martinfrancois/seizurecheck/issues/851) shows that an object which
flashes while it moves across the picture can pass all six rule sets without a word about this
video. A person whose eyes follow the object can see every flash. The line under "not checked" is
in every report, so it points at no video in particular.

## What Changes

- Every rule set warns of a possible flash on a moving object. The analysis measures the lit area
  of the frame, which movement leaves as it is and a flash changes. It warns when that area goes up
  and down over an area limit more often within a second than the flash limit allows, and no pixel
  sees enough of it for the verdict.
- The JSON report gains the warning kind `moving_flash`, and its schema version rises to 2.1. The
  summary and the HTML report show the warning and say that seizurecheck can't judge it.
- **BREAKING** `WarningKind` of the core and of the report crate gains `MovingFlash`, so a program
  that matches every variant has to name it.
- No verdict, failure or exit code changes, and "not checked" keeps its line.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: warns of a possible flash on a moving object.
- `report`: words the new warning.

## Impact

`crates/seizurecheck-core` (a new stage beside the counting, and the result), the command's
mapping, the report crate's model, words and schema, and the documentation.
