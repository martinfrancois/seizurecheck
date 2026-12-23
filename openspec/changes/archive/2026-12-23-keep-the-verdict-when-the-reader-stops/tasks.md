# Tasks

## 1. Tests first

- [x] 1.1 `a_reader_that_stops_early_leaves_the_exit_code_and_the_reports` and
      `a_reader_that_stops_early_leaves_the_exit_code_of_help_and_version` in
      `crates/seizurecheck-cli/tests/cli.rs`, which fail on the message and exit code 2
- [x] 1.2 `standard_output_on_a_full_disk_takes_the_verdict_and_the_reports_away`, which holds the
      other failures to write

## 2. Implementation

- [x] 2.1 `write_out` in `crates/seizurecheck-cli/src/run.rs`

## 3. Records and docs

- [x] 3.1 ADR 0520, the notes in ADR 0107 and ADR 0418, and the index
- [x] 3.2 `docs/reading-the-output.md`
- [x] 3.3 The affected tests and `openspec validate --strict` pass

## Workflow follow-up

- Archive the change in the same pull request, then run the full `ci/run`.
