## Why

A report path in a directory that does not exist, or one the user may not write to, was found
only after the whole analysis and the still frames, when the reports are written. On a long
film that throws the analysis away, and the message named the hidden side file the user never
asked for, because `tempfile` puts that file's path in its error.

## What Changes

- Before the file to check is read, each report that goes to a file (`--json PATH` other than
  `-`, and `--html PATH`) is checked by creating the side file the final write makes, in the
  report's directory, and removing it. A failure ends the run at once with exit code 2.
- The refusal names the option, the report path and the reason in words: the directory does
  not exist, or no file can be created in it. It says that nothing was checked.
- The check at the end stays, in case a directory goes away during the run, and its message
  also names the report path and not the side file. No message of the command names a
  `.seizurecheck-partial` file.
- The HTML report written without being asked is not probed: it falls back to the directory
  for temporary files already.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement that a report path that takes no file is refused before
  the file to check is read.

## Impact

`refuse_unwritable_report_paths`, `report_reason` and `error_words` in
`crates/seizurecheck-cli/src/run.rs`, a `before_checking` refusal in
`crates/seizurecheck-cli/src/no_verdict.rs`, tests in
`crates/seizurecheck-cli/tests/reports.rs` and `crates/seizurecheck-cli/tests/cli.rs`,
ADR 0413 and a note in ADR 0107.
