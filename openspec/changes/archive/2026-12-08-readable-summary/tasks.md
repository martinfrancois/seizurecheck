# Tasks

## 1. Tests first

- [x] 1.1 `the_rule_sets_come_in_the_order_of_the_readme` and
      `each_rule_set_has_the_short_name_of_the_readme` in the core crate's `tests/rule_set.rs`
- [x] 1.2 `the_summary_of_a_pass_starts_with_the_answer_and_fits_one_screen`,
      `the_summary_of_a_fail_names_each_failure_under_its_rule_set` and
      `the_first_line_gives_the_answer_and_the_exit_code` in `tests/reports.rs`
- [x] 1.3 `the_summary_is_coloured_only_where_asked` and the help test in `tests/cli.rs`
- [x] 1.4 The findings, time range and report-line tests read the new rows and labels

## 2. Implementation

- [x] 2.1 The order of `RULE_SETS` and `short_name`
- [x] 2.2 The brief words in the report crate and the short names in the HTML verdict list
- [x] 2.3 The layout, wrapping and styles in `summary.rs`, `--color` in `arguments.rs`, anstream
      in `run.rs`
- [x] 2.4 The not-checked words in the analysis, the schema and the example reports

## 3. Records

- [x] 3.1 ADR 0362, the notes in the ADRs it narrows and the entries in `docs/README.md`
- [x] 3.2 `docs/reading-the-output.md`, `README.md` and the pages with the old words

## Workflow follow-up

The change is archived in the same pull request.
