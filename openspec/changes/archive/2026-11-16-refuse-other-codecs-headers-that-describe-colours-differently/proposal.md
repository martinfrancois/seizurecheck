# Proposal

## Why

FFmpeg fills the colour tags a frame leaves unstated from its decoder context, and some
decoders copy a header's colours to the context only when the header states them. ADR 0192
refuses such H.264 and HEVC streams. FFmpeg's decoders for AV1, MPEG-4 Part 2 and PNG keep the
colours the same way: a join of a part whose headers state no colours and a part whose headers
state BT.709 decodes to six frames that all carry BT.709, and seizurecheck gave it a verdict on
colours some of its frames do not have.

Issue: [Frames of other codecs may take the colour tags of a later sequence
header](https://github.com/martinfrancois/seizurecheck/issues/171).

## What Changes

- The decoder reads the colour description of every AV1 sequence header and every MPEG-4 Part 2
  visual object header, the colour chunks of every PNG picture and the range comment of every
  Motion JPEG picture, and refuses the stream as not read when two differ.
- The check of each frame's tags against the first is kept with a ProRes join, as the AV1 join
  is now refused at its second sequence header.
- ADR 0196 records which other codecs seizurecheck has files of take each frame's colours from its
  own header. The decoders it does not read go to issue 178.
- No analysis version changes: no verdict that stands is altered.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: an AV1, MPEG-4 Part 2 or PNG stream whose headers describe the colours differently
  is not read, and the scenario of tags that change moves to ProRes.

## Impact

`crates/seizurecheck-decode/src/av1.rs`, `mpeg4.rs` and `png.rs` (new), `colour_descriptions.rs`,
`ffi/mod.rs`, ten new fixtures from `generate.sh` in place of `colour-changes.obu`, ADR 0196 and
a note in ADR 0075, the fixtures' README, the list of cases without a verdict in
`docs/reading-the-output.md`, the colour row of `docs/what-a-pass-does-not-cover.md`, and the
term "not read" in `CONTEXT.md`.
