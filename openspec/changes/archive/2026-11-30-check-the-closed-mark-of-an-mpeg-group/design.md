# Design

## Context

See proposal.md for why. FFmpeg 9.0.2 decodes a B picture that stands before the second I or P
picture of an MPEG stream with a grey frame as its forward reference when its group is marked
closed. In an open group it leaves them out, and seizurecheck counts them (ADR 0198). seizurecheck's
parser of the stream already finds these pictures in decoding order (`ForwardReference` in
`mpeg_video.rs`).

## Goals / Non-Goals

**Goals:**

- Judge the pictures FFmpeg decoded, every macroblock, skipped ones included.
- No change to the pixels of any file that decodes today.

**Non-Goals:**

- A macroblock reader of seizurecheck's own.
- A new patch to seizurecheck's FFmpeg build.

## Decisions

- The decoder of MPEG-1 and MPEG-2 video opens with `export_side_data=mvs`. FFmpeg then attaches
  one motion vector per prediction of each macroblock, with `source` below 0 for the picture
  shown before. ADR 0299 compares this with a reader of the macroblock layer and with a check in
  the patched FFmpeg.
- The parser marks the packet of each such B picture. FFmpeg returns a B picture as soon as it
  has decoded it, so the next frame after a marked packet must be that B picture, with the
  packet's presentation time; with a vector from the picture before, it is damage. Another frame,
  or the end of the stream, is not read.
- The check follows the parser and not the order FFmpeg returns frames in, because of MP4 edit
  lists. FFmpeg starts reading an MP4 file without fragments near an edit list's start, at a key
  frame where it finds a fitting one, else at a picture at or before the start, or at the first
  picture, and hands the packets before the start to the decoder without returning a frame for
  them (`AV_PKT_FLAG_DISCARD`). Where the list starts at a B picture after its I picture, the
  first frame returned is a B picture that rightly predicts from that I picture. A marked B
  picture in a discarded packet is checked too, because an edit may start inside the time it is
  shown for: the decoder clears the flag on that packet, checks the frame FFmpeg then returns, and
  leaves it out.
- The first frame of another type than B ends the export, and the decoder clears the flag on the
  open codec context, which FFmpeg reads again for each frame it returns while decoding. The
  decoder runs on one thread (ADR 0200), so no other thread reads the flag.
- A prediction from the picture before the group is damage, not "not read": the decoder had to
  make up part of a picture. A picture whose vectors seizurecheck cannot read, or that FFmpeg does
  not return next, is not read.

## Risks / Trade-offs

- [The export is FFmpeg's debugging output and could change form] → the fixtures with a true and a
  false mark fail when a change reports a prediction from the picture before the group in a
  checked B picture of a true-mark fixture, or hides every such prediction of a B picture that a
  false-mark fixture is refused at. They do not catch one that leaves out some of those
  predictions while others of the same picture remain, one confined to the B pictures after the
  first refused one, one that adds such a prediction to a picture that has one already, nor
  changes in the vectors' other fields.
- [FFmpeg attaches no vectors to a picture of intra macroblocks only, and none when it cannot
  allocate them] → such a picture at the start of a closed group is not read. A fixture with a B
  picture written by hand as intra macroblocks only drives this path.
- [The motion vector table changes what FFmpeg's error concealment logs where a slice is
  missing] → `explode` still fails the packet. Two fixture tests pin the new message.
- [Decoding cost] → measured at about 5 % of MPEG decoding with the export on throughout, about
  1 % with the flag cleared after the check (ADR 0299).
