## Why

An MPEG-2 stream that codes a frame as two field pictures got no verdict: seizurecheck refused every
field picture by name. Broadcast and camera material is often coded that way, so
[issue 104](https://github.com/martinfrancois/seizurecheck/issues/104) counts it as a refusal that
restricts clips for no reason. Two things stood in the way. The parser of seizurecheck read frame
pictures only, and FFmpeg decoded strictly failed every frame of two field pictures, because its
count of the macroblocks it decoded does not fit field pictures.

## What Changes

- A frame coded as two field pictures is read when one packet holds both, as FFmpeg's parser
  makes the packets of an elementary, a program and a transport stream. The second field picture
  has its own picture header and picture coding extension, the temporal reference of the first,
  the other parity and a coding type that may follow the first.
- The FFmpeg build seizurecheck links follows the macroblocks of each field picture from the first
  to the last when it decodes strictly, refuses a P field that predicts from a picture before
  the stream, and leaves out the B pictures of an open group after a first frame of an I field
  with a P field.
- A field picture that lacks a macroblock, two field pictures of different frames, zero bytes
  where a field picture was and one field picture alone in a packet stay refused.
- A recording that stops after the first field picture of its last frame, or inside either
  field picture, is analysed up to the frame before, as one that stops inside a frame picture.
- **BREAKING**: none. Every stream that got a verdict keeps it.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: frames of two field pictures are inside the set of MPEG-2 layouts the decoder
  reads, with the conditions above.
- `command-line`: the example of a layout that is not read is now a field picture in a
  progressive sequence.

## Impact

`crates/seizurecheck-decode/src/mpeg_video.rs`, the pinned FFmpeg build in
`crates/seizurecheck-decode/ffmpeg-pin.toml`, a writer of field picture streams in
`crates/seizurecheck-decode/tests/support/field_pictures.rs` with 23 new decoder fixtures, and the
documentation of the set. No analysis rule and no analysis version changes: no file that had a
verdict decodes to other frames.
