# Design

## Context

`h264_init_ps` in FFmpeg's `libavcodec/h264_slice.c` copies the tags of a sequence parameter set
to the decoder context only where the set states them. `export_stream_params` in
`libavcodec/hevc/hevcdec.c` resets them for an HEVC set that states none.
`fill_frame_props` in `libavcodec/decode.c` fills a frame's unspecified tags from the context
when the frame's buffer is taken and again when the frame is handed out. See proposal.md.

## Goals / Non-Goals

- Goal: no frame of an H.264 or HEVC stream is read with the tags of another set than its own.
- Goal: a stream whose sets all describe the colours alike is read as before.
- Non-goal: the alternative transfer characteristics message (issue 170) and other codecs
  (issue 171).

## Decisions

- `colour_descriptions.rs` holds a set's description (`Description`), the reading of the start
  of the video usability information that H.264 and HEVC share, and `Descriptions`, which holds
  the first set's description against every later one and keeps the first difference.
- `FrameNumbers` in `h264.rs` reads each set past the frame number fields to the colours, and
  says whether the sets differ. A set it cannot read that far differs from every set.
- `hevc.rs` finds the sets of an HEVC stream as FFmpeg does: in an `hvcC` record or a stream with
  start codes, in new configurations, and in packets with lengths or start codes. It reads the
  sets of every layer to the colours, as `ff_hevc_parse_sps` does, and keeps the last set and
  picture parameter set of each number, because FFmpeg keeps those of all layers in one list.
  Each slice of the base layer gives the description of the set it reaches through its picture
  parameter set. So a set of another layer counts where it replaces one the base layer uses,
  and the alpha layer of a file with transparency, whose own sets state the full range, does
  not.
- `Source::hold_next` asks the rule of the codec after each packet and ends with a `NotRead`
  fault before FFmpeg decodes it: at the packet whose set differs in H.264, at the packet whose
  slice first uses it in HEVC.
- `colour-changes.h264` is refused by the new rule, so the check of each frame's tags against the
  first is kept with an AV1 join, `colour-changes.obu`.

## Risks / Trade-offs

- [A join of two parts that both state their colours is refused as not read, where it was
  refused for its change of tags before] → no verdict either way.
- [The reading of a set must follow FFmpeg's fields up to the colours] → a set the reader
  cannot read differs from every set, also from another it cannot read, so a misread refuses
  rather than passes. A damaged set is then refused as not read rather than as damage, and
  there is no verdict either way.
- [FFmpeg gives the same tags for some descriptions that differ in their fields, such as an HEVC
  set without a video signal type and one with the narrow range and no colours] → such streams
  are refused, where FFmpeg would tag every frame alike.
