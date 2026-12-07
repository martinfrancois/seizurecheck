## Why

A WebM or Matroska file gives VP8 or VP9 video transparency through a second coded picture
beside each frame, in a block addition with the number 1. FFmpeg's own VP8 and VP9 decoders
leave that picture out, so seizurecheck gave a verdict on the opaque colour planes. A black clip
that switches between opaque and fully transparent five times a second, which flashes between
black and white on a white page, passed every rule set.

Refs: [issue 440](https://github.com/martinfrancois/seizurecheck/issues/440).

## What Changes

- Decoding ends with an error that seizurecheck does not read the video at the first packet of
  a VP8 or VP9 video stream that carries a Matroska block addition with the number 1. The
  reason names the transparency. Such a file had a verdict before and has none now.
- A track that says `AlphaMode` 1 while no packet carries the addition is decoded as before, and
  so is a packet whose block addition has another number.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement, "Transparency stored as a second coded picture", beside the one
  about the backdrop.

## Impact

`crates/seizurecheck-decode/src/ffi/mod.rs`, six new decoder fixtures with their generator
lines and digests, a decoder test module, a unit test, a command test, ADR 0331 and the note in ADR 0076.
No analysis rule, analysis version, report field or reference verdict changes. No file of the
real footage list carries a block addition, so the recorded results stay as they are.
