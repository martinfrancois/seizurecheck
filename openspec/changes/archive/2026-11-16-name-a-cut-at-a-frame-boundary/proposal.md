# Proposal

## Why

An elementary stream or an MPEG transport or program stream states neither its length nor its
number of frames. Cut at a frame boundary, it decodes without an error as a shorter, complete
video, and the report did not say that a pass covers only the frames the file has.

Issue: [Notice a stream without an index that ends
early](https://github.com/martinfrancois/seizurecheck/issues/13).

## What Changes

- Every file of these formats gets `Notes::unstated_length`, the JSON field
  `video.unstated_length` (schema 2.7), and a sentence in the summary and the HTML report.
- The decoder sorts the places H.264, HEVC and MPEG video pictures are shown at, and the sentence
  names how many pictures a hole near the end of the stream leaves out.
- No verdict and no analysis version changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the notes of a file say whether its format states its length, and name a hole in
  display order near the end.
- `report`: the video facts carry that note, and both reports name it.

## Impact

- `crates/seizurecheck-decode/src/display_order.rs`, `h264.rs`, `hevc.rs`, `stuffing.rs`, `info.rs`,
  `video_file.rs`, `ffi/mod.rs`
- `crates/seizurecheck-report/src/model.rs`, `html/`, the schema and the example reports
- `crates/seizurecheck-cli/src/mapping.rs`, `run.rs`, and the smoke test's digest
- ADR 0217, `CONTEXT.md`, `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md`
