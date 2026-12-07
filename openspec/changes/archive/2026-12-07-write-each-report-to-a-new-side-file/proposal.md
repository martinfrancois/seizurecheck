## Why

Each report is written beside its destination first and moved into place when every report is
complete. The side file had the fixed name `.<name>.seizurecheck-partial`, and the command opened
it with `std::fs::write`, which truncates a file that is there and follows a symbolic link. A link
at that name sent the report into another file, and the move left the link at the report's name.

## What Changes

- The side file is created new, under a name of `.`, six random characters and
  `.seizurecheck-partial`, and never through a file or a link already in the directory.
- A side file left by an earlier run no longer stands in the way.
- The report keeps the permissions it had: those of any new file under the user's umask.
- Two report paths that differ only in case still end the run with exit code 2 on a file system
  that ignores case: before it places the second report, the run checks that its path does not
  name the first one.
- The program depends on the `tempfile` crate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement that a report is written to a file the run creates.

## Impact

`write_everything`, `refuse_clashing_report_paths` and the new `written_beside`,
`names_a_placed_report`, `reports_in_one_file` and
`directory_of` in `crates/seizurecheck-cli/src/run.rs`,
`crates/seizurecheck-cli/Cargo.toml`, `Cargo.lock`, `release/THIRD-PARTY.txt`, tests in
`crates/seizurecheck-cli/tests/cli.rs`, ADR 0336 and a note in ADR 0107.
