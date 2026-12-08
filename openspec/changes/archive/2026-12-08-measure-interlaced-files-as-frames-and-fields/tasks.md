# Tasks

## 1. Tests first

- [x] 1.1 `a_rule_set_fails_when_either_measurement_fails_and_each_failure_names_its_measurement`,
      `the_transition_count_of_both_measurements_is_the_higher_one_at_each_time`,
      `a_report_measured_one_way_names_no_measurement` and the other new tests in
      `crates/seizurecheck-report/tests/presentation.rs`
- [x] 1.2 `an_interlaced_file_fails_a_flash_between_its_fields_without_an_option`,
      `each_failure_of_an_interlaced_file_names_the_measurement_that_found_it`,
      `a_progressive_file_is_measured_once_and_names_no_measurement`,
      `an_interlaced_file_the_field_model_does_not_admit_is_measured_as_frames_with_the_field_note`,
      `fields_measured_up_to_where_the_model_stops_keep_what_they_found`,
      `the_summary_names_the_measurement_of_a_failure_of_an_interlaced_file` and
      `the_presentation_option_is_gone` in `crates/seizurecheck-cli/tests/cli.rs`
- [x] 1.3 The field tests of `crates/seizurecheck-cli/tests/reports.rs` run without the option,
      and `a_file_the_field_model_refuses_at_its_first_picture_is_measured_as_frames` and
      `the_html_report_says_where_the_fields_stopped` cover a model that stops
- [x] 1.4 `mpeg2-field-patch-missing-a-late-pts.ts` from `generate.sh`, with its pinned digest

## 2. Implementation

- [x] 2.1 `found_in`, `RuleSetResult::measured_both_ways`, `presentation.stopped` and their
      checks in the report crate; the HTML sentence and the summary's words; the schema
- [x] 2.2 The second pass for the fields in `run.rs`, its memory estimate, the stills of each
      measurement and the failure indices of `presentation.rs`; `--presentation` removed

## 3. Records

- [x] 3.1 ADR 0364, the notes in ADR 0264 and ADR 0159 and their entries in `docs/README.md`
- [x] 3.2 `README.md`, `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md` and
      `CONTEXT.md`

## Workflow follow-up

The change is archived in the same pull request.
