# Tasks

## 1. Tests first

- [x] 1.1 `the_first_line_counts_passes_and_fails_and_gives_the_exit_code`,
      `the_summary_of_a_pass_starts_with_the_counts_and_fits_one_screen` and
      `the_summary_of_a_fail_names_each_failure_under_its_rule_set` in `tests/reports.rs`
- [x] 1.2 `a_run_writes_the_html_report_without_being_asked_and_names_it_last`,
      `the_summary_names_the_path_html_chose`, `no_html_writes_no_report_and_takes_no_html`,
      `json_on_standard_output_writes_no_html_report_unasked`,
      `a_working_directory_that_takes_no_report_sends_it_to_the_temporary_directory` and
      `a_report_no_directory_takes_keeps_the_verdict` in `tests/reports.rs`
- [x] 1.3 `the_evidence_notes_are_in_the_reports_and_not_in_the_summary` and the findings tests
      that check the lenient readings and the motion note
- [x] 1.4 `a_rule_set_that_fails_more_than_once_shows_its_first_failure_and_counts_the_rest`,
      `a_rule_set_that_fails_once_shows_that_failure_and_nothing_more` and
      `without_an_html_report_the_rest_of_the_failures_are_one_option_away` in `tests/reports.rs`,
      and `a_summary_can_list_the_failures_of_a_rule_set_from_the_earliest_start` in the report
      crate's `tests/html.rs`

## 2. Implementation

- [x] 2.1 The summary's layout in `summary.rs` and the words it takes from the report crate
- [x] 2.2 `Html`, `--no-html` and the automatic report in `arguments.rs` and `run.rs`
- [x] 2.3 The smoke test runs in its scratch directory and checks the automatic report

## 3. Records

- [x] 3.1 ADR 0355, ADR 0356, the notes in the ADRs they narrow and the entries in
      `docs/README.md`
- [x] 3.2 `docs/reading-the-output.md`, `README.md` and `release/README.txt`

## Workflow follow-up

The change is archived in the same pull request.
