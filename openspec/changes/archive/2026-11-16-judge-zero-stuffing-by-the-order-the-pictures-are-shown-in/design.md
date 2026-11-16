# Design

## Context

`Groups` in `stuffing.rs` proved the stuffing of one group of pictures of an MPEG-1 stream when
the next group header came: the temporal references of the group had to be 0 to n - 1 and the
next time code n pictures later. `HeldPackets` cut the zero bytes off a proven packet, because
FFmpeg's error detection `bitstream` fails more than 8 bits after the last macroblock.

## Goals / Non-Goals

- Goal: what ordinary encoders write at a constant bit rate gets a verdict, in MPEG-1 and
  MPEG-2, with and without group headers, to the end of the stream.
- Goal: a picture overwritten with zeros still gets no verdict.
- Goal: no file that has a verdict decodes differently, and decoding is not measurably slower.
- Non-goal: zero bytes after a header or an extension, and zero stuffing before a group that
  cannot confirm it. Each has an issue.
- Non-goal: field pictures and recordings cut out of a longer stream.

## Decisions

- `Shown` replaces `Groups`. It reads each packet's facts in the order of the stream and
  follows the order in which a decoder shows the pictures: a B picture at once, an I or P
  picture when the next one comes or the group or stream ends. It decides the zero bytes of a
  packet when a picture coded after them has been shown in its place.
- `HeldPackets` holds a packet with zero bytes to decide, and the packets after it, until
  `Shown` decides, at most 1,024 packets. A packet outside the set ends the wait with its own
  reason.
- The zero bytes stay in the packet, so no bit of a macroblock is cut. The MPEG decoders get
  `-bitstream+compliant` on top of the error detection of every decoder, which keeps the four
  other places where FFmpeg reads `bitstream` in `mpeg12dec.c`.
- `Syntax` refuses a set bit after 23 zero bits in a slice or in user data, 4 or more zero
  bytes after a header, an extension or user data, and between two slices as many as the
  headers of a picture take, because the pictures' numbers show nothing there.
- The time code count of ADR 0172 stays, for the end of a group, and learns the drop-frame
  count.

## Risks / Trade-offs

- The proof guards against damage, not against a stream edited to count right. ADR 0183 lists
  what it does not see.
- The five places and the 23 bits are read from FFmpeg 9.0.2. A new FFmpeg needs a look.
- Streams that stuff after a header, or before a group that cannot confirm it, are refused.
