## Why

`--distance` takes one distance. Someone whose viewers sit at several distances runs the check at
the nearest and at the farthest. A stripe pair can be too coarse to count from the nearest, too fine
from the farthest, and inside the band from a distance between them, so both runs pass it
([issue 606](https://github.com/martinfrancois/seizurecheck/issues/606)).

## What Changes

- `--distance` also takes a range, its nearest and its farthest distance joined by `..`, such as
  `50cm..150cm`. Each end has its unit.
- Under a range the pattern band takes its fine end from the nearest distance and its coarse end
  from the farthest, as the default does over its 3 to 9 picture heights.
- WCAG 2.3.1 and the Trace proposal measure their windows from both ends, and a frame fails when it
  fails in any of them.
- The JSON report gains `farthest_viewing_distance_mm`, and `schema_version` is 4.0. The summary
  and the HTML report name the range.
- **BREAKING** for Rust callers: `StatedViewingCondition::distance` returns a `Distance`, and the
  report's stated viewing condition has a new field.

One stated distance, the default and a size shown at give the same verdicts as before, so no
analysis version goes up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `viewing-condition`: a distance can be a range, and which windows it measures.
- `pattern-analysis`: the band over a range.
- `command-line`: the form of `--distance`.
- `report`: the farthest distance and the two figures of a stripe period.

## Impact

`crates/seizurecheck-core` (the viewing condition, the windows, the band and two interpretations),
`crates/seizurecheck-cli` (the parser and the mapping), `crates/seizurecheck-report` (the model, the
schema and the words), ADR 0590 with a note in ADR 0070, the README and the docs.
