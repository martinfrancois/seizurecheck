# Proposal

## Why

ADR 0197 read an H.264 stream with an alternative transfer characteristics message only where
every packet carried the message, because FFmpeg's frame threads of H.264 each kept the message
of their own packets. x264 writes the message with key frames alone, so its HLG streams got no
verdict. The decoder runs on one thread since ADR 0200, and on one thread FFmpeg gives every frame
the transfer function of the last message before it, as for HEVC.

Issue: [Read H.264 streams that carry the alternative transfer message with key frames
alone](https://github.com/martinfrancois/seizurecheck/issues/185).

## What Changes

- An H.264 stream needs the message before every IDR picture and before every picture before the
  first message, as an HEVC stream needs it before every picture that starts a coded video
  sequence. All messages still name one transfer function.
- A picture is held against the rule once, at its first slice.
- A message of an unspecified or unknown transfer function counts as a transfer function of its
  own, in H.264 and HEVC, since FFmpeg can give the frames after it another transfer function
  than the message names.
- Pictures before the first message are refused with an error that says so.
- The refusal of an H.264 stream speaks of coded video sequences, not packets.
- No analysis version changes: the analysis is the same. Most streams get the verdict they got
  before, and x264's HLG streams get one where they got none. Two kinds of stream get none where
  they got one: an HEVC stream with a message of an unspecified transfer function after one of
  HLG, and an H.264 or HEVC stream whose messages are all unspecified or unknown and come with
  some coded video sequences only.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: an H.264 stream with the message on key frames alone is read as HLG.

## Impact

`crates/seizurecheck-decode/src/alternative_transfer.rs`, `crates/seizurecheck-decode/src/h264.rs`,
`crates/seizurecheck-decode/src/hevc.rs`, seven new fixtures and one renamed from `generate.sh`, ADR
0201, notes in ADRs 0075 and 0197, `docs/README.md`, `docs/reading-the-output.md`,
`docs/what-a-pass-does-not-cover.md`, the fixtures' README.
