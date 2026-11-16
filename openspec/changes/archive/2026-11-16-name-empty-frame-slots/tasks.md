# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of the grid in `frame_slots.rs`
- [x] 1.2 The fixture `h264-missing-frame.mkv` names one slot; variable frame times and every
      other fixture but the two that lack frames name none
- [x] 1.3 The JSON field, the schema, the HTML note and the summary sentence

## 2. Implementation

- [x] 2.1 `r_frame_rate` in the stream facts, and `FrameSlots` fed with every yielded frame
- [x] 2.2 `Notes::empty_frame_slots` and the report's `video.empty_frame_slots`
- [x] 2.3 The sentence in the summary and the HTML report

## 3. Records

- [x] 3.1 ADR 0206, `docs/README.md`, `CONTEXT.md`, `docs/reading-the-output.md`, the row of
      `docs/what-a-pass-does-not-cover.md`
- [x] 3.2 `ci/run`

## Workflow follow-up

The change is archived in the same pull request.
