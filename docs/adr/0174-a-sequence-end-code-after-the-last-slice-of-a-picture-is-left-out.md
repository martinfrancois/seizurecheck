---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A sequence end code after the last slice of a picture is left out

Narrowed by
[ADR 0185](0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md),
which refuses a file where the stream goes on after a code this record leaves to FFmpeg, or where
a sequence header changes its values without a code, and by
[ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md),
which refuses every field picture and says of a layout this record refuses that seizurecheck does
not read it, not that the file is damaged, and by
[ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md),
which keeps zero bytes before a code in the packet and judges them, in MPEG-2 too, by the order
the pictures are shown in, and by
[ADR 0307](0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md),
which reads a sequence after the code whose first frame is two I field pictures and refuses
one whose first frame is an I field picture with a P field picture.

## Context and Problem Statement

ISO/IEC 11172-2 ends every MPEG-1 video sequence with the sequence end code `00 00 01 B7`
(clause 2.4.2.2), and ISO/IEC 13818-2 does the same for MPEG-2 (`video_sequence()`, clause
6.2.2). A stream that follows either standard to the letter therefore ends with the code, and a
stream joined from two sequences may carry it between them.
[Issue 99, streams that end with their sequence end code get no
verdict](https://github.com/martinfrancois/seizurecheck/issues/99) found that seizurecheck refuses such
streams with exit code 2.

The cause, read in FFmpeg 9.0.2:

* The parser of MPEG video (`mpeg1_find_frame_end` in `libavcodec/mpegvideo_parser.c`) ends a
  packet right after a sequence end code, so the code becomes the last 4 bytes of the packet of
  the picture before it.
* The decoder (`decode_chunks` in `libavcodec/mpeg12dec.c`) hands each slice the rest of the
  packet, up to the packet's end, not up to the next start code. At the end of the last row of a
  picture, `mpeg_decode_slice` counts the bits left in that rest. Without the code, they are the
  0 to 7 zero bits that pad the slice to a whole byte. With it, they are those bits plus the
  32 bits of the code: 38 in the fixture of the issue. The first 23 of them are zero, so FFmpeg
  without error detection accepts them, but with `bitstream`, which seizurecheck sets
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)), more than 8 bits left is an
  error: `end mismatch`, and the slice is concealed.
* A packet that holds only the 4 bytes of the code is read by FFmpeg as the end of the stream,
  without that check. The parser makes such a packet only when no picture comes before the code.
* With the code left out, FFmpeg reads the next sequence header as a repeat within the same
  sequence and keeps what it set up for the sequence before. When the new sequence has other
  parameters, that goes wrong: FFmpeg drops the I or P picture it holds back when the new
  sequence sets `low_delay` or changes a field that makes it set itself up anew, such as
  `progressive_sequence` at some heights; it keeps the colour description of the sequence
  before when the new one has none; and it decodes an MPEG-1 sequence after an MPEG-2 one with
  the MPEG-2 sequence's coding of coefficients, which can turn every picture white. A decoder
  that follows the standards ends the sequence at the code and starts the next one afresh.
  Draining FFmpeg and calling `avcodec_flush_buffers` at the code does not help: the flush
  resets the pictures it holds, but not those fields.

The same reading of the rest of the packet is why
[ADR 0172](0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md) exists:
zero stuffing at the end of a packet is counted the same way.

How does the decoder read a stream that ends a sequence with the code as the standards ask,
without letting damage near the code through?

## Decision Drivers

* A damaged file never gets a verdict
  ([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)).
  Here a file is damaged when a decoder that follows the standard could show other pictures
  than the ones seizurecheck analysed.
* A stream whose syntax the standard allows as it stands gets a verdict.
* `bitstream` stays on, so FFmpeg's check keeps covering every bit of every slice.
* One mechanism for what is left out at the end of an MPEG packet: the held packets of ADR 0172.

## Considered Options

* Leave the code out before an independent sequence that repeats the parameters of the one
  before
* Leave the code out before any independent sequence, and drain and flush FFmpeg at the code
* Leave out every code at the end of a packet
* Send the code to FFmpeg as a packet of its own
* Keep refusing such files

## Decision Outcome

Chosen option: "Leave the code out before an independent sequence that repeats the parameters
of the one before", because it gives the standard's own streams a verdict on exactly the pictures
that every decoder following the standard shows, and refuses every stream where the code may
stand for damage or where decoders may show different pictures. An independent sequence is a new
sequence whose pictures do not depend on the pictures before the code.

### Which code is left out

The decoder checks the code in one place only: where it ends a packet right after the last slice
of a picture, which is where FFmpeg's parser puts it. A code anywhere else goes to FFmpeg
unchecked, and FFmpeg reads past it: after user data or a `sequence_error_code`, at the start of
a packet or alone in a packet, as a Matroska file can store it.
[Issue 112](https://github.com/martinfrancois/seizurecheck/issues/112) covers those codes and what
follows them.

The decoder holds back a packet of an MPEG-1 or MPEG-2 video stream that ends in the 4 bytes of a
sequence end code, when the start code before them is a slice's (codes 0x01 to 0xAF, clause
2.4.2.1). It leaves the code out when the stream ends after it, or when all of these hold:

* the next packet starts with a sequence header;
* every sequence header in that packet is byte for byte the same as the last one before the
  code;
* read from the start of that packet, its sequence extensions, sequence display extensions and
  sequence scalable extensions (clause 6.2.2.3 of ISO/IEC 13818-2 and the ones after it) set,
  before each of its pictures and at its end, byte for byte the last one of each kind set before
  the code, and none of a kind that was not set before. Those before the code count wherever
  they stood, also after a group header, where FFmpeg reads a sequence display extension too;
* its first picture is an I picture that codes a whole frame (`picture_structure`, clause
  6.3.10 of ISO/IEC 13818-2);
* the picture after that I picture, in the same packet or the next, is an I or a P picture, or
  the stream ends first.

In every other case the file gets no verdict, and the message says why:

* Anything but a sequence header at the start of the packet after the code. After
  `sequence_end_code` the standards allow nothing but a new sequence, so the rest of a slice
  that the code was written into or a group of pictures whose sequence header is gone show
  damage or a stream outside the standards. Zero bytes there are refused too: stuffing before a
  new sequence is allowed, but zeros that nothing follows are not, and they are the shape in
  which [a missing last row passes FFmpeg](https://github.com/martinfrancois/seizurecheck/issues/106).
* A new sequence whose first picture is not an I picture. It predicts from a picture that the
  new sequence does not have.
* A first I picture that codes one field of a frame. Its frame takes two pictures, which a
  Matroska or AVI file may store in two packets, and the picture that may predict from before
  the code is the one after the second field. The decoder does not follow fields, so it refuses.
* A B picture right after the first I picture. In an open group it predicts from the last
  picture before the code, which a decoder that starts the new sequence afresh no longer holds;
  FFmpeg leaves such a B picture out without an error. In a closed group (`closed_gop`, clauses
  2.4.2.4 and 2.4.3.3) it predicts only from the I picture, but a group marked closed in error
  would show other pictures in each decoder, and no header tells the two apart.
* A new sequence with other parameters: another size, picture rate, `low_delay`, frame
  structure or colour description, an MPEG-1 sequence after an MPEG-2 one, or another sequence
  header hidden after the first in the same packet. FFmpeg would read it with fields of the
  sequence before, as the context says.

The decoder refuses these itself instead of sending the packet to FFmpeg whole. Sent whole, the
code would let the slice before a missing last row end cleanly, and FFmpeg's error concealment
lets the last row of an MPEG-2 picture with an odd number of rows go missing without an error
([issue 106, a missing last row of an MPEG-2
picture](https://github.com/martinfrancois/seizurecheck/issues/106)).

When the code is left out, the decoder sends the packet without its last 4 bytes and turns those
bytes into zero bytes, the padding FFmpeg asks for after a packet's data. FFmpeg then reads the
packet exactly as the packet of the same picture in a stream without the code: its own check
still covers the bits after the last macroblock. FFmpeg then reads the new sequence as a repeat
of the sequence header within one sequence, which the standards allow, and with the same
parameters, an I picture first and no B picture after it, that shows the pictures a decoder
starting the new sequence afresh shows.

In an MPEG-1 stream, zero bytes between the last slice and the code are stuffing under ADR 0172:
its groups of pictures must show that no picture is missing, and the packet is sent without both
only when they do. Otherwise the packet goes to FFmpeg whole, and its `end mismatch` refuses it.

The code is part of the syntax of both standards, so a verdict on such a file relies on no
interpretation, and no verdict lists one for it. No analysis version goes up: every file the rule
changes got no verdict before
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### What the checks catch, and what no check can

Damage near the code is refused:

* A set bit between the last slice and the code: FFmpeg reads it after the last macroblock and
  reports `end mismatch`.
* The code written into a slice: the rest of the slice follows the code, not a sequence header.
* The last slice cut short and the code after it, with a new sequence or nothing after the code:
  with the code left out, FFmpeg reads zeros where the slice's data should go on and reports it.
* The last row's slice missing and the code after it: with the code left out, the slice before
  runs into the end of the packet and FFmpeg reports it; with the code kept, the decoder
  refuses the file itself.
* A new sequence that needs a picture from before the code, and a group that lost its I picture
  after the code.

A whole sequence that is missing between two sequence end codes, with nothing in its place, is a
stream the standards allow as it stands: every player shows the same pictures, and no check can
tell what was there. That is the gap
[ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md) records for a missing frame, and
the shape ADR 0172 accepts for zeros in place of a joined clip.

### Consequences

* Good, because MPEG-1 and MPEG-2 streams that end with the code, or join sequences of the same
  parameters with it, get a verdict on the pictures they hold.
* Good, because the bits after the last macroblock stay under FFmpeg's check, and every file in
  which the code may stand for damage gets no verdict.
* Bad, because a stream that puts zero stuffing between the code and the next sequence header is
  refused, although the standards allow stuffing before a start code. None of the fixtures or
  clips does that.
* Bad, because a new sequence after the code that starts with a closed group whose B pictures
  come right after the I picture is refused, although the standards allow it and every decoder
  shows it the same when the flag is right.
* Bad, because a stream that joins sequences of other sizes, rates or other parameters with the
  code is refused, although the standards allow it. FFmpeg cannot be made to start afresh at the
  code, so seizurecheck cannot show that it reads such a sequence as every decoder does.
* Bad, because the decoder holds back the packet with the code until the next one or two packets
  are read.
* Bad, because a code that does not end a packet after a slice is not checked yet, and a file
  that joins an MPEG-2 sequence and an MPEG-1 sequence with such a code still gets a verdict on
  pictures FFmpeg decodes wrongly
  ([issue 112](https://github.com/martinfrancois/seizurecheck/issues/112)).
* Bad, because a new sequence after the code whose first I picture is coded as two fields is
  refused, although the standards allow it. MPEG-2 field pictures in an elementary, program or
  transport stream get no verdict anyway, as FFmpeg reports an error at their first field
  ([issue 104](https://github.com/martinfrancois/seizurecheck/issues/104)).

### Confirmation

`crates/seizurecheck-decode/src/stuffing.rs` holds the rule and its unit tests: a code at the end of
the stream, one that waits for the picture after the first I picture, a closed and an open group
with an I, a P, a B or no picture after its I picture, in the same packet or the next, an I
picture coded as a frame or as fields, a sequence without a group header, a new
sequence that starts with a P or a B picture, another sequence header, other extensions, a
sequence display extension that the new sequence leaves out, before or after the group header
of the sequence before, a second header in the packet and user data in between, the rest of a
slice, a bare group header or zero bytes after the code, a code after headers only, a code alone
and a code that bytes follow, and zero stuffing before the code in a group that the next group
confirms and in the last group.

`crates/seizurecheck-decode/tests/decode/end_codes.rs` decodes the fixtures from `generate.sh`:

* `mpeg1.m1v`, `mpeg2.m2v`, `mpeg1-joined.m1v` and `mpeg2-joined.m2v` with the code at the end
  or between the joined sequences decode to the pictures and times of the files without it, and
  `digests.txt` pins each pair to one digest.
* The `unproven-` fixtures with the code before an open group, before and after a sequence
  with `low_delay`, before interlaced frames after progressive ones, and before an MPEG-1
  sequence after an MPEG-2 one are refused, and so are the `damaged-` fixtures with a set bit
  before the code, the code in a slice, the last slice cut short before the code, and the last
  row missing before a kept code.

## Pros and Cons of the Options

### Leave the code out before an independent sequence that repeats the parameters of the one before

The decoder would hold a packet that ends in the code until the stream after it shows that only
a new sequence follows, one with the same parameters and whose pictures do not predict from
before the code.

* Good, because the result is the stream FFmpeg and every decoder that follows the standards show
  the same way.
* Bad, because it reads sequence, group and picture headers next to FFmpeg.
* Bad, because joins of sequences with other parameters stay refused.

### Leave the code out before any independent sequence, and drain and flush FFmpeg at the code

The decoder would end FFmpeg's stream at the code, take every picture it holds back, and call
`avcodec_flush_buffers` before the new sequence.

* Good, because FFmpeg outputs the picture it held back, whatever the new sequence sets.
* Bad, because the flush resets only the pictures and two flags (`flush` in
  `libavcodec/mpeg12dec.c`). `low_delay`, the colour description and the coding of
  coefficients stay from the sequence before. An MPEG-1 sequence of flashing frames after an
  MPEG-2 sequence came out all white and passed.

### Leave out every code at the end of a packet

The decoder would drop the last 4 bytes of any packet that ends in the code after a slice.

* Good, because it is the smallest change.
* Bad, because a code written into a slice would cut the slice there, and the rest of the slice
  would reach FFmpeg as a packet of its own, which it may read without an error.
* Bad, because an open group after the code would get a verdict on B pictures that other
  decoders show differently.

### Send the code to FFmpeg as a packet of its own

The decoder would split the packet into the picture and a packet of 4 bytes.

* Good, because FFmpeg reads a packet of only the code as the end of a sequence and outputs the
  picture it holds back.
* Bad, because it does so only when the sequence before has no `low_delay`, and it keeps the rest
  of its state: after a sequence with `low_delay` it outputs the last picture again when the next
  sequence comes.

### Keep refusing such files

The decoder would stay as it was, and FFmpeg's `end mismatch` would refuse the file.

* Good, because it needs no code.
* Bad, because a stream that follows the standard to the letter gets no verdict.

## More Information

Measured on 2026-11-15 with FFmpeg 8.1.3 (the Alpine package `generate.sh` uses) on copies of
`mpeg1.m1v` and `mpeg2.m2v` with the code appended: `-err_detect bitstream` reports
`end mismatch left=39` and `left=36` on the last picture, and seizurecheck built from `main` at
7cdee68 refuses both at frame 7. The two left counts are the 32 bits of the code plus the bits
that pad the last slice to a byte. None of the three MPEG clips of the real footage ends with the
code.

Files built to test the rule, each with the code before a new sequence: one that sets
`low_delay` and one of interlaced frames after progressive frames 48 lines high each lost a frame
when FFmpeg read on, and an MPEG-1 sequence of flashing frames after an MPEG-2 sequence came out
all white after a drain and a flush. All three are refused now. A stream that starts a group
without its I picture, or changes its parameters in a repeated sequence header without the code,
gets a verdict on `main` with or without this rule: [issue 107, MPEG streams that break header
rules FFmpeg does not check](https://github.com/martinfrancois/seizurecheck/issues/107).

The clause numbers of ISO/IEC 11172-2 come from the text of its Draft International Standard, as
in ADR 0172. Those of ISO/IEC 13818-2 are the ones decoders cite for its syntax tables; no
edition of its text was at hand. Both standards give the start codes and the first fields of the
sequence, group and picture headers the same values and places, so one reader serves both.

Look at this again when FFmpeg's pinned version changes, or when a file turns up that this rule
refuses although every decoder would show it the same way.
