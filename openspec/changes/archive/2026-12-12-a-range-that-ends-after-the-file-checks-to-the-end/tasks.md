# Tasks

## 1. Tests first

- [x] 1.1 `a_range_that_ends_after_the_file_is_stated_as_ending_where_the_file_does` and the
      updated `a_range_must_start_within_the_file` in `crates/seizurecheck-cli/src/time_range.rs`
- [x] 1.2 `a_time_range_that_ends_after_the_file_checks_to_the_end` and the updated
      `a_time_range_the_file_does_not_have_gets_no_verdict` in
      `crates/seizurecheck-cli/tests/time_range.rs`
- [x] 1.3 The refusal test in `time_range.rs` checks that the message names `1:01:30`

## 2. Implementation

- [x] 2.1 `starts_after_the_file` checks only the start, and `stated` clamps `to` to the end and
      marks the range
- [x] 2.2 `ends_at_the_file_end` in `report::TimeRange`, skipped by the JSON and the schema, and
      the brief and HTML words
- [x] 2.3 The help of `--to` and `docs/reading-the-output.md`

## 3. Records

- [x] 3.1 ADR 0409, the note in ADR 0154 and the entry in `docs/README.md`

## Workflow follow-up

The change is archived in the same pull request, and `ci/run` runs on the archived tree.
