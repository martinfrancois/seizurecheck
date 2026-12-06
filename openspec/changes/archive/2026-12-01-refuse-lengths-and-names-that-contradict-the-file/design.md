## Context

FFmpeg's AVI reader reads the chunks of a file without an index in the order they are stored. It
passes over `JUNK` by its length and searches a chunk whose name it does not know byte by byte
(`avi_sync` in `libavformat/avidec.c`). Its MXF reader goes from item to item by their lengths.
Neither says when the file ends inside a chunk or an item. A decoder logs a missing feature as a
warning, which seizurecheck's log callback did not read.

## Goals / Non-Goals

**Goals:** refuse each of these with the byte where it is, without refusing a file a real tool
writes; refuse a GIF that Chromium does not show.

**Non-Goals:** a walk over every item of an MXF file, which professional writers vary too much
for; damage that keeps the lengths and names consistent, which stays on the limits page.

## Decisions

- `avi_indexes::contradiction` reads the chunks of `movi` once, when the file opens, with the
  rules `stored_in_order` already uses for FFmpeg, and keeps the first finding.
- `mxf::contradiction` reads the items from the furthest packet of any stream FFmpeg read, when
  the reading ends, because only then is that packet known.
- The findings come when the reading ends, after the checks of a stated length, so their
  messages stay first. At a packet FFmpeg marks as corrupt, the AVI chunk whose data starts at
  the packet's position, or the MXF item whose key starts there, is read, and only that the file
  ends inside it replaces the mark.
- The log callback keeps the last warning of each thread and turns the line of
  `missing_feature_sample` from a decoder seizurecheck opened, or one of FFmpeg's own video decoders,
  into an error that names the feature.
- `plays::gif_statement` refuses a GIF whose first signature is not at byte 0.

## Risks / Trade-offs

FFmpeg's H.264 decoder reports "Late SEI" through the same function, so a stream with an SEI
message after the slices of a picture is refused when frame threads decode it. None of the 419
valid files measured is refused for it. A refusal at the end of the reading names the frame after
the last one the decoder returned; the byte in the message says where the fault is.
