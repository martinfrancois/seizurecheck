# Tasks

## 1. Tests first

- [x] 1.1 `a_report_is_written_to_a_new_file_and_never_through_a_link`,
      `a_report_gets_the_permissions_of_any_new_file` and
      `a_report_with_the_longest_name_is_written` in `tests/cli.rs`
- [x] 1.2 `a_report_whose_path_names_one_already_placed_gives_no_verdict` in `run.rs` and
      `a_link_at_a_report_path_is_replaced_by_the_report` in `tests/cli.rs`

## 2. Implementation

- [x] 2.1 `written_beside` with `tempfile::Builder`, `persist` and the check of the placed
      reports in `write_everything`
- [x] 2.2 tempfile in `Cargo.toml`, `Cargo.lock` and `release/THIRD-PARTY.txt`

## 3. Records

- [x] 3.1 ADR 0336, the note in ADR 0107 and the entries in `docs/README.md`

## Workflow follow-up

The change is archived in the same pull request.
