# Tasks

## 1. Tests first

- [x] 1.1 `says_that_wcag_2_3_1_is_level_a_and_which_criteria_are_not_checked` in
      `crates/seizurecheck-report/tests/html.rs`, pinning the line in the HTML summary and under
      the WCAG verdict

## 2. Implementation

- [x] 2.1 The WCAG note in `notes()` in `crates/seizurecheck-report/src/html/view.rs`
- [x] 2.2 Update the checked-in `crates/seizurecheck-report/tests/data/example-report.html` with
      the line in both places, as `checked_in_example_matches_the_template` compares it

## 3. Documentation

- [x] 3.1 The row in `docs/what-a-pass-does-not-cover.md`, the line in
      `docs/standards/wcag-2-3-1.md` and the README table row for WCAG, each naming 2.3.1's
      Level A and the criteria not checked, with issue 393

## Workflow follow-up

- Archive this change in the same pull request.
- Run `ci/run` on the archived tree.
