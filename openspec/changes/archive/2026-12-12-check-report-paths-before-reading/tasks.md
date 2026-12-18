# Tasks

## 1. Tests first

- [x] 1.1 `a_report_in_a_missing_directory_is_refused_before_the_file_is_read` and
      `a_report_under_a_regular_file_is_refused_before_the_file_is_read` in `tests/reports.rs`,
      for `--json` and `--html`, with a file to check that does not exist so the report
      refusal comes first
- [x] 1.2 No `.seizurecheck-partial` file in the message of
      `a_report_already_in_place_is_removed_when_a_later_one_fails` in `tests/cli.rs`

## 2. Implementation

- [x] 2.1 `refuse_unwritable_report_paths` in `run.rs`, right after
      `refuse_clashing_report_paths`, creating the side file through `side_file` and dropping it
- [x] 2.2 `report_reason` and `error_words` in `run.rs`, used by the probe, by `cannot_write`
      and by the reason for the automatic report, so no message names the side file
- [x] 2.3 `NoVerdict::before_checking` in `no_verdict.rs`, with its unit test

## 3. Records

- [x] 3.1 ADR 0413, the note in ADR 0107 and the entries in `docs/README.md`

## Workflow follow-up

- [x] Validate the change with `openspec validate check-report-paths-before-reading --strict`
- [x] Run `cargo test -p seizurecheck-cli --test reports` and `cargo test -p seizurecheck-cli`

The change is archived in the same pull request, and the full `ci/run` runs on the archived
tree.
