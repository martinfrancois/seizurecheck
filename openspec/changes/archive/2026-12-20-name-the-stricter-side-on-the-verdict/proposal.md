## Why

Where a standard's text is silent, seizurecheck sometimes reads it so that more videos fail and
evaluates the reading under which fewer do. The HTML report says under each failure whether it
rests on such a reading alone, but the verdict line, in the summary and in the HTML report, says
only "fail". On 2026-12-01 martinfrancois decided to keep two results and to name the reading
next to the verdict instead of adding a third result (issue 384).

## What Changes

- An interpretation whose applied reading is the stricter side of a point the text is silent on
  is marked so in the core, by its lenient reading.
- When every failure of a rule set rests on such a reading, the summary names it on the rule
  set's first row, and the HTML report names it under the verdict, in the list of verdicts and in
  the rule set's section.
- Flashes that move and break the limit during such a failure are not in the list of failures. When
  one of their changes reaches outside the failure's bounds, the verdict names nothing, because
  they can be other flashes.
- A choice of how to measure, a reading whose lenient side leaves out a rule the text states, and
  a reading seizurecheck does not evaluate are never named there.
- No verdict, exit code or JSON value changes. No analysis version changes.
- The table of ADR 0165 gets `leading-edge-spacing-on-synchronized-red`, which the analysis adds
  to a synchronized red failure.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the HTML report names the stricter side every failure of a fail rests on.
- `command-line`: the summary names it too, the one finding of the lenient readings it gives.

## Impact

`crates/seizurecheck-core` (the class of each lenient reading, where the flashes that move were,
and `moving_flashes_elsewhere` in the result), `crates/seizurecheck-report` (two fields kept out of
the JSON, the sentence and the template), `crates/seizurecheck-cli` (the summary row and the
mapping), ADR 0453, the notes of ADR 0165, ADR 0355 and ADR 0362,
`docs/README.md`, `CONTEXT.md` and `docs/reading-the-output.md`.
