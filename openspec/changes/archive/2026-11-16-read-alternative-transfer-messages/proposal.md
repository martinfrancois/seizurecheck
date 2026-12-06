# Proposal

## Why

FFmpeg gives H.264 and HEVC frames the transfer function of an alternative transfer
characteristics message and keeps it in force for later parts without one. Its H.264 decoder
keeps the message per frame thread, so the frames of a stream with the message on key frames
alone get HLG or BT.2020 by the thread that decodes them. seizurecheck gave a join of an HLG part
with the message and a part without it a verdict on HLG for all frames, and the H.264 stream a
verdict or none by the number of processors.

Issue: [An alternative transfer characteristics message can give H.264 and HEVC frames another
transfer function](https://github.com/martinfrancois/seizurecheck/issues/170).

## What Changes

- The decoder reads the alternative transfer characteristics messages of H.264 and HEVC streams.
- A stream is read with the message's transfer function where every packet (H.264) or every
  coded video sequence (HEVC) carries the same message, and refused as not read otherwise.
- No analysis version changes: no verdict that stands is altered.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a stream whose alternative transfer characteristics messages do not come alike
  with every part FFmpeg reads on its own is not read.

## Impact

`crates/seizurecheck-decode/src/alternative_transfer.rs` (new), `h264.rs`, `hevc.rs`, `ffi/mod.rs`,
seven new fixtures from `generate.sh`, ADR 0197 and a note in ADR 0075, the fixtures' README,
the list of cases without a verdict in `docs/reading-the-output.md`, and the row of the message in
`docs/what-a-pass-does-not-cover.md`.
