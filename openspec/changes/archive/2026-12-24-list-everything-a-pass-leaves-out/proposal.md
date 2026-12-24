# Proposal

## Why

[Issue 928](https://github.com/martinfrancois/seizurecheck/issues/928): a pass can leave out part of a file, and
each such part is a field of its own in the JSON report. A program that reads the ones it knows reports a plain
pass when a later release adds one, and it has to compare sentences to accept an entry of `not_checked`.

## What Changes

- **BREAKING**: the JSON report has one list, `not_covered`, of everything in the file that a pass says nothing
  about. Each entry has an `id` that keeps its meaning and a `text` for people. It replaces `not_checked` and
  `fields_not_measured`.
- The list also names a cut last picture, the other video streams and the file outside a time range.
- A report whose list contradicts its video is refused.
- The summary says when a cut last picture was left out, and says where the file ends for every range that ends
  there.
- The page of what a pass does not cover explains each id.
- The example for automatic pipelines reads the list alone.
- No verdict changes, so no analysis version rises.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the list of what a pass does not cover in the file.
- `command-line`: the summary on a cut last picture and on a range that ends with the file.

## Impact

The JSON report, its schema, both example reports, `Report::new` and the pages that name the two fields. The schema
version stays 4.0, which is not released yet.
