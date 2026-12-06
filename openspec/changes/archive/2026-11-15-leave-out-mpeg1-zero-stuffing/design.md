# Design

## Context

`Source::feed` in `crates/seizurecheck-decode/src/ffi/mod.rs` sends each packet to FFmpeg as the
demuxer gives it. FFmpeg's MPEG-1 decoder, in `mpeg_decode_slice`, reports `end mismatch` when
more than 8 bits are left after the last macroblock of a picture and `bitstream` is on, and
conceals the slice. See proposal.md for the clip that shows it.

## Goals / Non-Goals

- Goal: the zero bytes the standard allows before a start code no longer refuse an MPEG-1 file
  whose groups of pictures show that no picture is missing.
- Goal: every bit that is not stuffing stays under FFmpeg's check, and a picture overwritten with
  zeros still refuses the file.
- Non-goal: MPEG-2, which has the same check and optional group headers (issue 98).

## Decisions

- The decoder shortens the packet before FFmpeg reads it, rather than ignoring the message
  afterwards: by the time FFmpeg logs, it has concealed the slice.
- `length_without_stuffing` decides the length from the packet's bytes alone. It looks only at
  packets that end in at least 3 zero bytes after a slice. FFmpeg's end check refuses such a
  packet when its slice reaches the last row of the picture, and a picture whose last slice ends
  earlier is incomplete, which the decoder refuses through FFmpeg's error flags. So no packet
  that decodes today changes.
- The byte after a last set bit stays, because the end-of-block code `10` can put the slice's
  last bit into it.
- `Groups` reads the sequence, group and picture headers of every packet and decides a group
  with a packet that ends in such zero bytes when the next group header arrives or the stream
  ends: temporal references 0 to n - 1 in the order the decoder shows the pictures (a B picture
  at once, an I or P picture once the next one comes or the group ends), and the next time code
  n pictures on, at the same rate.
  The time code alone finds pictures lost between two group headers that are still there; the
  temporal references find pictures lost inside a group.
- The packet after the zero bytes must start with a picture header or a sequence header. A
  sequence header comes only right before a group header, so zeros before a bare group header
  may stand where one was, with other quantiser matrices.
- `HeldPackets` holds back such a packet and every packet after it until its group is decided,
  so FFmpeg never reads a shortened packet whose group could still turn out incomplete, even in
  a run that stops early. A group that cannot be shown complete, because of a drop-frame time
  code, a broken link, a missing or short header, a reserved picture rate, a rate change, a
  wrapping time code, more than 1,024 packets, or the end of the stream, goes to FFmpeg whole.
  That gives the file the outcome it had before, and FFmpeg's own message.
- Only the length FFmpeg reads changes. The packet's data and its padding stay where they are.

## Risks / Trade-offs

- [A last macroblock whose trailing zero bits spill past the byte that stays] → FFmpeg reads
  past the end and the file is refused, as before.
- [Zeros in place of a repeated sequence header or user data between two pictures] → the groups
  still add up and the file gets a verdict; ADR 0172 names it.
- [A later FFmpeg splits MPEG-1 packets elsewhere] → the stuffed fixture's pinned digest and the
  tests on changed copies show it.
