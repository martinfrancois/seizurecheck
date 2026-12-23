# Proposal

## Why

A verdict can rest on an open reading of a standard's text, and step 4 of the
[four-step procedure](../../../../docs/adr/0015-four-step-procedure-for-interpretations.md) asks that
the report says where. ADR 0110 left every failure unmarked, because the core listed
interpretations per rule set and not per failure. Issue 34 asks that each failure says which
interpretations it rests on, and each rule set whether the video would pass under the lenient
readings.

## What Changes

- The core evaluates, exactly, the lenient readings of eight interpretations, such as Ofcom's nine
  frames read as nine frames of the video in place of 360 ms. Each failure says which of them
  remove it alone and whether they remove it together. Each rule set gets a verdict under the
  lenient readings seizurecheck evaluates. The verdict itself stays the one of the applied readings.
- Each interpretation has a class: evaluated, applied reading is the lenient one, not evaluated
  (it needs a second run of a stage), or no reading to test. ADR 0165 lists all of them.
- A failure that remains under every evaluated reading names the interpretations of its kind
  whose lenient readings seizurecheck does not evaluate.
- Frame numbers are limited to 2^30 - 1. A later frame ends the analysis with no verdict.
- The JSON report goes to schema version 2.3 with the new fields; the HTML report and the summary
  say what the lenient readings do. No verdict, failure, count, area or analysis version changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: lenient readings per failure and per rule set, and the highest frame number.
- `report`: the fields and the words for them, in place of the unmarked failures of ADR 0110.
- `command-line`: the summary says what the lenient readings do.
- `ofcom-annex-1`: a failure at 30 frames per second rests on `nine-frames-are-360-ms` alone.

## Impact

- `seizurecheck-core`: the interpretation classes, the counting stage, the relaxed tier, the pattern
  rule and the frame clock.
- `seizurecheck-report`: schema 2.3, two new report errors, the HTML report.
- `seizurecheck-cli`: the mapping and the summary.
- ADR 0165, ADR 0110 narrowed, `CONTEXT.md`, `docs/reading-the-output.md`,
  `docs/performance.md`.
