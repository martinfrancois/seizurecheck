# Proposal

## Why

A pass ends with one sentence: seizurecheck does not check flashes on a moving object yet, so a pass
says nothing about them. A reader takes that for the whole list of what a pass leaves out. It is
not. seizurecheck applies readings of the texts under which fewer videos fail than under other
readings, open issues describe videos that pass though they should fail, and a player can show
other pictures than the ones FFmpeg decodes. Those cases sit in decision records, a maintainer page
and issues, and no report points to them
([issue 165](https://github.com/martinfrancois/seizurecheck/issues/165)). martinfrancois's rule is a
definite verdict per standard and version, never a claim that a video is harmless, so a reader of
a pass must be able to find every known limit of it from the report.

## What Changes

- A new page, `docs/what-a-pass-does-not-cover.md`, lists every known case a pass does not cover, in
  four groups: what seizurecheck does not look for, readings that can pass what another reading fails,
  open defects where a pass can be wrong, and pictures a player may show differently.
- The summary and the HTML report say, after what seizurecheck does not check, that these are not the
  only cases a pass does not cover, and point to the page: the summary by its address, the HTML
  report by a link. The address follows the record links: the release tag for a release build,
  `main` for any other.
- The JSON report gains `what_a_pass_does_not_cover`, the page's path in the repository, so the
  schema goes from 2.4 to 2.5.
- A test fails when the code classes an applied reading as the lenient one and the page has no
  row for it with the same rule sets, or when a report names something as not checked and the
  page has no row for it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: what the report says next to what seizurecheck does not check, and the new JSON field.
- `command-line`: the summary's sentence about what seizurecheck does not check.

## Impact

- `seizurecheck-report`: the model, the HTML view and template, the schema and the checked-in example
  reports.
- `seizurecheck-cli`: the summary.
- `seizurecheck-core`: a test in `tests/rule_set.rs` that reads the page.
- `xtask`: the smoke test's pinned digest, which covers the JSON report.
- No verdict, failure, result digest or analysis version changes.
