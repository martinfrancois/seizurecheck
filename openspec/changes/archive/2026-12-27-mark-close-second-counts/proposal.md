# Proposal

## Why

[Issue 1182](https://github.com/martinfrancois/seizurecheck/issues/1182): for nearly half of the failures that come
after some seconds of other footage, the HTML report shows no marked picture, because the second count differs from
the check by a few pixels.

## What Changes

- The report marks the pixels of a second count whose flash area, readings and rectangle are up to 2% from those of
  the check. When area or rectangle differ, the caption gives both counts.
- Above 2% it still marks nothing, and gives both counts with the reason.
- The outline stays the one of the check. No verdict, count or area changes, and neither does the JSON report.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: how close the second count must be, and what the report says when it differs.
- `report`: the caption of a marked picture whose second count differs from the check.

## Impact

`marking.rs` of `crates/seizurecheck-core`, `html/marks.rs` of `crates/seizurecheck-report` and `marks.rs` of
`crates/seizurecheck-cli`.
