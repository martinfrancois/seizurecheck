# Proposal

## Why

A time range that starts inside a failure for scene changes under the NHK/JBA guideline reports
the failure from the range's first frame, and its area came from the frames of the range alone.
When those frames hold no scene change of their own, the report said "Largest scene change: 0% of
the frame" against the limit of 80%, although every scene change covers at least 80%
([issue 76](https://github.com/martinfrancois/seizurecheck/issues/76)). The verdict was right; the
number contradicted it.

## What Changes

- A failure for scene changes that reaches into a time range is still reported from the range's
  first frame, but its area counts the scene changes of its frames in the margin before the range
  too, so it keeps the largest scene change of the frames that put it over the limit.
- The whole file's results stay as they are: there a failure starts at a scene change, so the area
  is the one it had before. No verdict moves and no analysis version changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: a new requirement says which frames the area of a failure for scene changes
  comes from in a time range.
- `command-line`: a new requirement says that the reports of a time range keep that area, and
  names the one case where it can differ from the whole file's.

## Impact

- `crates/seizurecheck-core/src/analysis.rs`: the state of a rule set's scene changes keeps the most
  pixels of one scene change since the count last went over the limit.
- Tests: `crates/seizurecheck-core/tests/flash/time_range.rs` and
  `crates/seizurecheck-cli/tests/time_range.rs`.
- The summary, the JSON report and the HTML report change for such a range only, because they
  show the core's area.
