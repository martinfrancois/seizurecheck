# Proposal

## Why

A stream that lost a frame no other frame depends on decodes without an error, and seizurecheck
analyses the frames it has. A lost frame takes its flash with it, so a pass on such a file can be
wrong, and the report did not say that the file lacks a frame.

Issue: [A missing frame the decoder reports no error
for](https://github.com/martinfrancois/seizurecheck/issues/12).

## What Changes

- The decoder compares the frame times with the grid of the frame rate FFmpeg gives the stream
  (`r_frame_rate`) and counts the slots of that grid that hold no frame, when the frames sit on
  the grid.
- The JSON report gives them in `video.empty_frame_slots`, and the schema goes to 2.6.
- The summary and the HTML report name them in one sentence with every verdict.
- No verdict and no analysis version changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the notes of a file include the slots of its frame rate that hold no frame.
- `report`: the video facts include those slots, and both reports name them.

## Impact

- `crates/seizurecheck-decode/src/frame_slots.rs`, `info.rs`, `video_file.rs`, `timing.rs`,
  `ffi/mod.rs`
- `crates/seizurecheck-report/src/model.rs`, `html/`, the schema and the example reports
- `crates/seizurecheck-cli/src/mapping.rs`, `run.rs`
- ADR 0206, `CONTEXT.md`, `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md`
