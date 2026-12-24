## Why

The report shows when a video fails and a still of each failure, but not where in the picture the
whole video flashes ([issue 596](https://github.com/martinfrancois/seizurecheck/issues/596)). An
editor who has to darken one lamp or one sign has to find it failure by failure.

## What Changes

- The analysis can add up the transitions a rule set took into account for its flash limits in square cells
  of the picture.
- The HTML report shows a flash map for each rule set that counted any: white squares over one
  darkened frame, with a legend in numbers.
- The JSON report has the numbers of the grid in `flash_map`, and `schema_version` is 4.0.
- **BREAKING** for Rust callers: `Report::to_html_with_marks` and
  `Report::html_writer_with_validated_stills` take the frame of the maps.

No verdict changes, so no analysis version goes up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the flash map of a rule set.
- `report`: the map in both reports.

## Impact

`crates/seizurecheck-core` (each path that counts transitions), `crates/seizurecheck-report` (the
model, the schema and the page), `crates/seizurecheck-cli` (the frame of the map and the memory
estimate), ADR 0591 and the docs.
