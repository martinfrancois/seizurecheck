# Tasks

## 1. Tests first

- [x] 1.1 Fixtures in the section "Edit lists that start or end inside a frame" of `generate.sh`,
      the decoder tests in `edit_lists.rs` and the command test
      `a_flash_in_a_frame_an_edit_list_shows_in_part_is_counted`, which fail on `main`
- [x] 1.2 Unit tests of the edit list reader, the mapping of each form and the frame slot grid

## 2. Implementation

- [x] 2.1 `mp4::edit_list`, `edit_list.rs`, `ignore_editlist` and the queue of shown frames in
      `ffi/mod.rs`, and `FrameSlots::restart`
- [x] 2.2 The check of B pictures decoded with a grey frame reads no discard mark: FFmpeg returns
      the B pictures before an edit, and the edit list leaves them out
- [x] 2.3 Review: a later edit between two frames or inside the last, frames out of order at an
      edit, fragments with negative composition offsets, header versions other than 0 or 1, and
      streams without a track
- [x] 2.4 Every rule set's analysis version up by one, and the real-footage results recorded again

## 3. Records

- [x] 3.1 ADR 0308, the note in ADR 0206, `docs/README.md`, `CONTEXT.md`, the row of
      `docs/what-a-pass-does-not-cover.md` and the fixtures README

## Workflow follow-up

The change is archived in the same pull request.
