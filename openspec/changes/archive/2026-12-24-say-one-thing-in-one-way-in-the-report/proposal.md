# Proposal

## Why

[Issue 929](https://github.com/martinfrancois/seizurecheck/issues/929): `end` in the JSON report was the last frame of a
failure and the first frame after a count. A program that cuts by the wrong one keeps a failing frame. Fixed values had
two spellings, missing values two forms, and nothing said which texts a program may compare. After 1.0.0 each of these
could only be corrected with a new major version.

## What Changes

- **BREAKING**: a stretch in `transition_counts` gives the first frame after it in `until` and no longer in `end`.
- **BREAKING**: the duration limit of a relaxed tier has `first_transition` and `last_transition` for `since` and
  `until`, so `until` has one meaning.
- **BREAKING**: the fixed values of `presentation` have underscores, such as `top_field_first`.
- **BREAKING**: every field is always in the report, null or an empty list where there is nothing to give.
- The schema and the pages say which frame an end is, and which texts keep their meaning.
- No verdict changes, so no analysis version rises.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the meaning of ends, missing values and names in the JSON report.

## Impact

The JSON report, its schema, the example report and the pages about it. The schema version stays 4.0, which is not
released yet.
