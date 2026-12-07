# Tasks

## 1. Tests first

- [x] 1.1 `control_characters_print_as_their_escapes`,
      `empty_text_and_text_of_control_characters_alone` and
      `text_without_control_characters_is_unchanged` in `terminal.rs`
- [x] 1.2 `a_reason_and_a_file_name_with_control_characters_print_as_escapes` in
      `no_verdict.rs` and `a_file_name_with_control_characters_reaches_the_terminal_as_escapes`
      in `progress.rs`
- [x] 1.3 `every_control_character_in_a_string_is_written_as_an_escape` in the report crate
- [x] 1.4 `control_characters_in_a_file_name_print_as_escapes`,
      `control_characters_in_a_refused_rule_set_print_as_escapes`,
      `control_characters_in_an_unknown_option_print_as_escapes` and
      `a_video_whose_name_holds_control_characters_is_checked_and_reported_without_them` in
      `tests/cli.rs`

## 2. Implementation

- [x] 2.1 `terminal.rs` with `line`
- [x] 2.2 `NoVerdict`'s `Display`, `arguments::refused`, `clap_refusal` and the progress line use
      it
- [x] 2.3 `pretty_json` escapes U+007F to U+009F

## 3. Records

- [x] 3.1 ADR 0335 and its entry in `docs/README.md`

## Workflow follow-up

The change is archived in the same pull request.
