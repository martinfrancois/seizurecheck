## Why

On Windows a report path longer than about 260 characters can no longer be written. The report's
side file is moved into place with `tempfile`'s `persist`, which passes the destination to
`MoveFileExW` without the `\\?\` verbatim prefix that `std::fs::rename` added before, so a long
destination ends the run with exit code 2 instead of writing the report.

## What Changes

- On Windows the command gives `persist` verbatim absolute paths, for the side file's directory
  and for the destination, so a report path over 260 UTF-16 code units is written.
- A test on Windows writes a report to a path over 260 UTF-16 code units.
- ADR 0336 says what tempfile 3.27.0's `persist` does on Windows, and that the command gives it
  verbatim paths there.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a scenario for a report path over the Windows path limit under the requirement
  that a report is written to a file the run creates.

## Impact

`persist`, `verbatim` and `with_verbatim_prefix` in `crates/seizurecheck-cli/src/run.rs`, the
Windows test `a_report_beyond_the_windows_path_limit_is_written` in
`crates/seizurecheck-cli/tests/cli.rs`, and ADR 0336. No new crate, and no change off Windows.
