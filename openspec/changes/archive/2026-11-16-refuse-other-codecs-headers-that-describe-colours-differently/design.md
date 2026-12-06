# Design

## Context

`fill_frame_props` in FFmpeg's `libavcodec/decode.c` fills a frame's unspecified tags from the
decoder context when the frame's buffer is taken and again when the frame is handed out.
`libdav1d_init_params` in `libavcodec/libdav1d.c`, `mpeg4_decode_visual_object` in
`libavcodec/mpeg4videodec.c` and `populate_avctx_color_fields` in `libavcodec/pngdec.c` copy
colours to the context only where the header states them. See proposal.md.

## Goals / Non-Goals

- Goal: no frame of an AV1, MPEG-4 Part 2 or PNG stream is read with the tags of another header
  than its own.
- Goal: every codec seizurecheck has fixtures or real footage of is checked, from FFmpeg's source
  and with a join where the codec has an encoder.
- Non-goal: decoders seizurecheck has no files of (issue 178), and the alternative transfer
  characteristics message (issue 170).

## Decisions

- `colour_descriptions.rs` names the headers of each codec (`Headers`), so one message serves
  sequence parameter sets, sequence headers and visual object headers.
- `av1.rs` reads the units of the configuration and of each packet and every sequence header up
  to `color_config()`. A header it cannot read that far differs from every header.
- `mpeg4.rs` finds the start codes of visual object sequences, visual objects and pictures. A
  picture before any visual object header counts as described by none, since it takes whatever
  the context holds.
- `png.rs` compares the colour chunks of each picture with the first picture's. A picture whose
  chunks it cannot follow changes nothing, as FFmpeg reports it at error level.
- `mjpeg.rs` finds the comment `CS=ITU601` in each picture, as FFmpeg's decoder keeps the
  narrow range it states for every later picture.
- `PacketRule` in `ffi/mod.rs` gets one variant per codec, and the error of each becomes
  `DecodeError::NotRead`.

## Risks / Trade-offs

- [Two AV1 parts that both state their colours are refused at the second header, where the
  frames showed the change before] → no verdict either way.
- [The AV1 reader must follow the fields before `color_config()`] → a header it cannot read
  is refused, not taken as alike, and unit tests cover the timing information, the operating points
  and the reduced header.
- [PNG pictures whose chunks differ but give the same tags are refused] → such streams are
  joins or edits, and the refusal names the chunks.
