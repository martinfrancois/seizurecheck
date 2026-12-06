## Context

ADR 0186 gives MPEG-1 and MPEG-2 video a verdict only inside a set of layouts that seizurecheck reads
itself, and decodes with FFmpeg's strict error detection, which fails a picture that lacks a
macroblock. Field pictures were outside the set by name. FFmpeg's parser puts the two field
pictures of a frame into one packet. FFmpeg 9.0.2 decoded strictly fails every such packet: it
counts a slice of a field picture as two macroblock rows of the frame and cannot tell which
macroblocks a field lacks.

## Goals / Non-Goals

**Goals:** a verdict for a sound stream of field pictures on the frames a decoder that follows
the standard shows; a refusal for one that lost a part of a field picture, a field picture or
the pairing of its fields; no change for any stream that has a verdict.

**Non-Goals:** field pictures stored one in a packet, as Matroska, MP4 and AVI may store them;
the proof of presentation of ADR 0264 for field pictures; a cut recording whose first packet
with a sequence header starts with a second field picture.

## Decisions

- `Syntax::packet` reads one frame a packet: one frame picture, or two field pictures. After the
  slices of a first field picture it reads the second with its own picture header, picture
  coding extension, extensions and slices. One `PacketFacts` stands for the frame, so the proof
  of zero stuffing, the order the pictures are shown in and the times stay as they are.
- The second field picture has the temporal reference of the first, the other parity and a
  coding type the standard puts after the first. FFmpeg checks none of the three.
- A field picture has half the macroblock rows of an interlaced frame, and a slice at the first
  macroblock of each. Fewer zero bytes may stand between the two field pictures than the
  headers of a picture take, the limit that already holds between two slices.
- The FFmpeg build gets a fifth patch. With strict error detection it follows the macroblocks
  of each field picture: every slice starts where the one before ended, and the field ends at
  its last macroblock. It refuses a macroblock of a P field that reads a picture FFmpeg made
  up, and leaves out B pictures of an open group while the frame before the stream is made up.
- A frame of an I field with a P field counts as an I picture in the proof of zero stuffing.
  The patch refuses a macroblock of that P field that reads the frame before, which the
  standard forbids, so no such frame reads a picture that zero bytes may stand for.
- `frame_pred_frame_dct` may be set in a field picture. The standard clears it there, a sample
  of FFmpeg's test suite sets it in all its 706 field pictures, and FFmpeg, libmpeg2 and the
  MPEG reference decoder do not read it in a field picture.
- A packet that ends after a first field picture, or before the last row of either field
  picture, may end a recording: it is left out like a frame picture cut short.

## Risks / Trade-offs

A stream with 17 or more zero bytes of stuffing between its two field pictures stays refused,
and so does the first frame after a sequence end code when it is an I field with a P field.
Both are named in the refusal.
[ADR 0307](../../../../docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md)
has the measurements and what stays outside the set.
