# Tasks

## 1. Tests first

- [x] 1.1 `mxf_mov_and_mp4_field_presentation_takes_each_pictures_time_from_the_container`,
      `the_chroma_rows_of_interlaced_h264_belong_to_the_fields_in_turn` and
      `the_field_model_names_the_condition_a_container_file_does_not_show` in
      `crates/seizurecheck-decode/tests/decode/presentation.rs`
- [x] 1.2 `a_strobe_near_the_frame_rate_in_a_1080i25_mxf_or_mov_file_fails_in_its_fields` and
      `the_summary_and_the_reports_name_the_condition_the_field_model_finds_unmet` in
      `crates/seizurecheck-cli/tests/cli.rs`, and the new fixtures in
      `an_interlaced_file_fails_a_flash_between_its_fields_without_an_option`
- [x] 1.3 The fixtures from `generate.sh`, with their pinned digests

## 2. Implementation

- [x] 2.1 `ContainerClock`, `mp4::sample_durations` and `Unproved` in the decode crate
- [x] 2.2 `fields_not_measured`, the HTML note and the schema; the reason in the summary
- [x] 2.3 `sample_durations_of`, which refuses an MP4 or MOV file whose sample table contradicts
      itself, fragmented files included, and the MPEG-2 header checks for MXF and MOV

## 3. Records

- [x] 3.1 ADR 0368, the note in ADR 0264 and the entries in `docs/README.md`
- [x] 3.2 `docs/what-a-pass-does-not-cover.md` and `docs/reading-the-output.md`
