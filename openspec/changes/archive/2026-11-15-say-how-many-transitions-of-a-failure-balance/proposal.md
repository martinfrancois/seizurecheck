# Proposal

## Why

seizurecheck counts the transitions of every pixel, so a fast pan or a credits crawl can fail a rule
set without flashing, and two attempts to take motion out of the count were measured and not
adopted
([ADR 0140](../../../../docs/adr/0140-motion-stays-in-the-flash-count.md),
[ADR 0156](../../../../docs/adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md)).
A reader of a report can't tell such a failure from a flash without looking at the still frames,
and nothing in the report says to look. Step 4 of the
[four-step procedure](../../../../docs/adr/0015-four-step-procedure-for-interpretations.md) asks
that a report says where an open reading affects a verdict.

seizurecheck can't tell which failures come from motion. It can measure a cheap sign: where the
picture moves, about as many pixels turn brighter as darker in the same frame, and where an area
flashes, its pixels turn one way at a time.

Issue: [A flash failure that may come from motion doesn't say so in the report](https://github.com/martinfrancois/seizurecheck/issues/72).

## What Changes

- The analysis counts, for each failure for luminance flashes, the transitions of the pixels of
  its flash area over its frames, and how many of them are balanced: they lie in a box of the
  frame where the rising and the falling ones differ by a quarter of their number or less at
  that frame.
- From one eighth on, the failure names the interpretation `motion-counts-as-flashing`, and its
  rule set lists it. The failure does not rest on it: whether the video would pass without
  motion is not known.
- The JSON report gives both numbers and their share on the failure, in the new field
  `balanced_transitions`. The schema goes to version 2.2. Nothing is removed or renamed.
- The HTML report says under such a failure how many of its transitions are balanced, that
  motion, lights that are lit in turn and noise make such transitions, that seizurecheck counts all
  of them as flashing, and that the still frames show which it is. The summary of the command
  gives the share on the failure's line and the interpretation with the others.
- No verdict, failure, area or count changes, and no analysis version.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: a failure for luminance flashes counts its balanced transitions and names
  the interpretation from one eighth on.
- `report`: the field `balanced_transitions`, schema version 2.2, and the words under a failure
  that names an interpretation without resting on it.
- `command-line`: the summary gives the share on the line of such a failure.

## Impact

- `seizurecheck-core`: a new module that counts the transitions of the flash area in boxes on the
  bands of rows, a field on a failure, an interpretation that all six rule sets list.
- `seizurecheck-report`: a field and a type in the model, a check, the schema, the template.
- `seizurecheck-cli`: the mapping and one more part of a failure's line in the summary.
- Readers of schema 2.1 keep working: the change adds one field and one interpretation.
- Time: one more pass over the transitions of a frame for each counting stage of luminance
  flashes, measured in
  [ADR 0158](../../../../docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md).
