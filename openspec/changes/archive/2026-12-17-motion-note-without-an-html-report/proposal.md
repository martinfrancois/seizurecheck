## Why

The summary's note under a failure that may come from motion ended "the report's stills show
which", also when no HTML report was written, as with `--no-html`. The user was sent to stills that
do not exist ([issue 603](https://github.com/martinfrancois/seizurecheck/issues/603)).

## What Changes

- Where no HTML report was written, the note ends with "run again with --html PATH to write the
  report whose stills show which". That holds for `--no-html` and for an automatic report that no
  directory took.
- With an HTML report, the note stays as it is.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the summary's note on balanced transitions without an HTML report.

## Impact

`crates/seizurecheck-cli/src/summary.rs`, `crates/seizurecheck-cli/tests/findings.rs` and
`docs/reading-the-output.md`. The reports, the verdicts and the exit codes do not change.
