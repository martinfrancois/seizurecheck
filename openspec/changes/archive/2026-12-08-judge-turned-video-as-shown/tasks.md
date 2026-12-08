# Tasks

## 1. Tests first

- [x] 1.1 `a_picture_stored_on_its_side_is_judged_as_the_same_picture_stored_upright` in the
      command-line crate's `tests/reports.rs`, over flashes and stripes stored upright and on
      their side in MP4 and MOV
- [x] 1.2 `a_file_that_asks_for_a_turn_by_45_degrees_gets_no_verdict` and
      `a_file_that_asks_for_a_turn_by_89_6_degrees_gets_no_verdict` in `tests/cli.rs`, and
      `the_interpretation_of_a_turned_file_says_how_the_picture_is_turned` in `tests/reports.rs`
- [x] 1.3 `each_turn_and_mirror_gives_the_frames_the_ffmpeg_program_shows` and the stored-frame
      tests in the decode crate's `tests/decode/orientation.rs`

## 2. Implementation

- [x] 2.1 `DisplayMatrix` and `Orientation` in `orientation.rs`, read in `ffi/mod.rs`
- [x] 2.2 `PresentedVideo` turns each frame and states the shown format
- [x] 2.3 The interpretations and the refusal in the command-line crate
- [x] 2.4 ADR 0365, the limits page, the README and the docs index
