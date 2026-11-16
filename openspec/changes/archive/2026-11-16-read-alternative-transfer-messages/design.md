# Design

## Context

`h264_init_ps` in FFmpeg's `libavcodec/h264_slice.c` and `export_stream_params_from_sei` in
`libavcodec/hevc/hevcdec.c` set the transfer function of the decoder context from the last
message read. `hevc_update_thread_context` hands the message from one frame thread to the next;
`ff_h264_update_thread_context` does not. See proposal.md.

## Goals / Non-Goals

- Goal: an HLG broadcast that carries the message in every part is read as HLG, as before.
- Goal: no frame gets the transfer function of another part's message, and the outcome does not
  depend on the number of processors.
- Non-goal: a report line that a verdict rests on the message.

## Decisions

- `alternative_transfer.rs` reads the messages of an SEI unit as FFmpeg does, and holds each
  picture against them: in the scope of a packet for H.264, of a coded video sequence for HEVC.
- The H.264 reader passes it SEI units and slices; the HEVC reader passes it prefix SEI units,
  those of the configuration apart, and the first slice of each base-layer picture, with whether
  the picture starts a coded video sequence.
- The packet rules of `ffi/mod.rs` turn an error into `DecodeError::NotRead`.

## Risks / Trade-offs

- [H.264 streams with the message on key frames alone are refused, also on one processor] →
  they were refused on most computers already, at the first frame whose tags changed. Issue 185
  holds reading them on one frame thread.
