---
status: superseded by [ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md)
date: 2026-11-15
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Zero stuffing after the last slice of an MPEG-1 picture is left out

[ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md) replaces this
decision: it leaves the zero bytes in the packet and takes them for stuffing, in MPEG-2 too,
where the pictures shown around them are numbered without a gap, and keeps this record's count
of the time code for the end of a group.

Narrowed by
[ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md),
under which seizurecheck itself refuses a packet whose zero bytes this rule does not show to be
stuffing, where this record sent it to FFmpeg whole, and says that it does not read the layout,
not that the file is damaged.

## Context and Problem Statement

The decoder runs FFmpeg's decoders with the error detection `bitstream` and takes every error in
FFmpeg's log for damage
([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)). At the end of the last slice of a
picture, FFmpeg's MPEG-1 decoder counts the bits that are left in the packet after the last
macroblock. It reports `end mismatch` and conceals the slice when the count is below zero, when
the first of those bits are not all zero, or, with `bitstream`, when more than 8 bits are left.

`dog-cart-1947-4x3.mpg` of the real footage
([real-footage.md](../reference-set/real-footage.md), finding 2) got no verdict because of that
check. Three of its pictures end with 2,598, 5,888 and 2,661 bits after the last macroblock, and
every one of those bits is zero. A sequence header follows each of them. ISO/IEC 11172-2 lets an
encoder write any number of zero bytes before a start code (`next_start_code()`, clause 2.3), so
the bits are stuffing, and FFmpeg without `bitstream` decodes all 127 frames without a message.
[Issue 38, an MPEG-1 clip that FFmpeg plays gets no
verdict](https://github.com/martinfrancois/seizurecheck/issues/38) asks whether the bits are damage.

Zero bytes alone cannot say that. A picture overwritten with zeros looks the same to FFmpeg's
parser: it joins the zeros to the packet before, as if they were stuffing after that packet's
last slice. In a copy of a fixture with its second picture overwritten, FFmpeg with `bitstream`
reports `end mismatch left=1547`, and without the check the file decodes with one picture fewer
and no error. So legal stuffing and a lost picture differ only in the picture that is missing.

How does the decoder let legal stuffing through and still refuse a file whose bits after the
last macroblock are damaged, or that lost a picture where the zeros are?

## Decision Drivers

* A damaged file never gets a verdict
  ([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)).
* The pixels the analysis gets are the ones the encoder wrote, never concealed ones.
* `bitstream` stays on for every codec, MPEG-1 included, so every other check it turns on keeps
  working.
* No file that gets a verdict today decodes differently, and no file that is refused today gets a
  verdict unless the stream itself shows that nothing is missing.
* A run over part of a file is held to the same rule as a run over the whole file.

## Considered Options

* Leave the zero bytes out where the groups of pictures show that no picture is missing
* Leave the zero bytes at the end of an MPEG-1 packet out without a further check
* Ignore the `end mismatch` message when the bits left are zero
* Turn off `bitstream` for MPEG-1
* Keep refusing such files

## Decision Outcome

Chosen option: "Leave the zero bytes out where the groups of pictures show that no picture is
missing", because it gives the clip a verdict on the pixels its encoder wrote, keeps FFmpeg's
check on every bit that is not stuffing, and refuses every file in which the zeros may stand
where a picture was.

### Which bytes are left out

Before the decoder sends a packet of an MPEG-1 video stream to FFmpeg, it looks at its end. When
the packet ends in at least 3 zero bytes and its last start code before them is a slice's, codes
0x01 to 0xAF (clause 2.4.2.1), the decoder sends the packet without those zero bytes, once the
groups of pictures show that no picture is missing (below). When the last byte before them ends
in a set bit, the first zero byte stays, because the end-of-block code `10` that ends most
macroblocks can put the slice's last bit there. FFmpeg's own check then covers the rest: the bits
left after the last macroblock must be zero and at most 8. Any packet whose end does not match
stays as it is.

Why 3 bytes: a macroblock of MPEG-1 ends in at most 11 zero bits (motion code 12 of Table 2-B.4,
`0000010000`, with its sign and the longest residual), and FFmpeg accepts up to 8 zero bits after
it. A packet that ends in 3 zero bytes has at least 24 zero bits after its last set bit, more
than both together, so FFmpeg refuses it today whatever its last macroblock. A packet with fewer
zero bytes may decode as it is, and the decoder leaves it alone.

The packets keep their memory and their data. The decoder only lowers the length it hands to
FFmpeg, and the bytes after that length are zero, as FFmpeg asks of the padding after a packet's
data.

### What shows that no picture is missing

MPEG-1 puts every picture in a group of pictures, whose header carries a time code (clauses
2.4.2.4 and 2.4.3.3), and every picture carries a temporal reference, its place in display order
within the group, from 0 (clauses 2.4.2.5 and 2.4.3.4). The time code is that of the picture
with temporal reference 0, counted at the picture rate rounded to whole pictures per second
(29.97 counts as 30). The decoder reads these headers from every packet. A group with a packet
that ends in such zero bytes is complete when all of these hold:

* the temporal references of the group's n pictures are 0 to n - 1 in the order the decoder shows
  the pictures: a B picture as soon as it is decoded, an I, P or D picture once the next of those
  is decoded or the group ends (`picture_coding_type`, clauses 2.4.2.5 and 2.4.3.4);
* the next group's time code, at the same picture rate, is this group's plus n pictures;
* each packet after such zero bytes starts with a picture header or a sequence header.

Pictures lost after the zero bytes change the count between two group headers that are still
there, so the second check finds them, also when a whole group or a group header went with
them. The first finds pictures lost within a group, and a group whose header went with them.
It also finds zeros in place of a picture that a B picture is shown before: the review of this
change built a group coded I0 P2 B1 with the P picture overwritten and the next time code set
to count two pictures. The references 0 and 1 count right, but the decoder would show B1 before
I0, against the order they give.
`closed_gop` does not enter the count: it says whether the first B pictures of a group refer to
the group before, and they are counted either way. Where it matters is below.

The third check is about the headers between pictures. After the last slice of a picture, the
stream holds the next picture header, or a group header with an optional sequence header right
before it (clauses 2.4.1 and 2.4.2.2). A sequence header can load other quantiser matrices, and
the pictures after it decode wrongly without them, with no error from FFmpeg. Zeros followed by
a picture header or a sequence header cannot stand where a sequence header was. Zeros followed by
a group header can, so they keep the group from being shown complete. The review of this change
built that file: two encodings with different matrices, joined, with the second's sequence
header overwritten with zeros.

The decoder holds back a packet with such zero bytes, and every packet after it, until the
group has ended: at the next group header or at the end of the stream. A complete group's
packets go to FFmpeg without the zero bytes. A group that is not shown complete sends them whole,
so FFmpeg's `end mismatch` refuses the file exactly as it did before this rule. No packet reaches
FFmpeg before its group is decided, so a run that stops early, such as one over a time range,
gets no frame decoded from a packet that was shortened without proof.

A group is not shown complete, and keeps its zero bytes, when:

* it or the next group has a drop-frame time code, because the dropped picture numbers make the
  count depend on the minute;
* it or the next group sets `broken_link`, because such a group may follow an edit;
* a sequence header between the two changes the picture rate;
* a picture lies outside any group, a group header is too short to read, or the picture rate is
  reserved in the table of clause 2.4.3.2;
* the time code wraps past 23:59:59;
* a packet after the zero bytes starts with a group header, user data or anything else that is
  not a picture header or a sequence header;
* it has more than 1,024 packets, more pictures than a 10-bit temporal reference can number,
  which also bounds how many packets the decoder holds back;
* it is the last group of the stream. Nothing after it counts its pictures, so a picture lost at
  its end cannot be told from stuffing.

FFmpeg skips the first B pictures of a stream that starts in the middle of an open group, so zero
bytes after them reached no check before this rule, and such a file got a verdict. It still
does: when its group is not shown complete, the packet goes to FFmpeg whole, as before.

The clause numbers come from the text of the Draft International Standard of ISO/IEC 11172-2; the
numbers of the 1993 edition were not at hand to compare.

### What the checks catch, and what no check can

A file whose zero bytes pass these checks is, with the zeros left out, a stream whose syntax
ISO/IEC 11172-2 allows as it stands, with temporal references and time codes that agree. Every
decoder that follows the standard decodes every picture in it and shows the pictures seizurecheck
analysed. A damaged file gets no verdict
([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)) because a decoder hides the
damage with grey or repeated blocks, and the analysis would pass pictures nobody checked. A
stream with a part removed cleanly has no damage to hide: seizurecheck judges the pictures a file
shows, not the file somebody meant to write, and nothing in a stream can prove what its editor
meant.

The three checks guard against accidents. The temporal references catch zeros in place of
pictures inside a group, of a picture a B picture is shown before, and of a group header with
pictures after it. The time codes catch zeros in place of pictures between two group headers
that are still there and of a whole group whose time codes count on. The packet after the zeros
catches zeros in place of a sequence header before a bare group header. The last group catches
zeros in place of the last pictures of a stream. These shapes pass, and the review of this
change built each one:

* Zeros in place of the last pictures of a group, when the pictures left are still shown in the
  order their temporal references give, with the next group's time code changed to count
  without them. With the zeros left out, the stream is a legal one whose time codes count its
  pictures, and every player shows the same pictures.
* Zeros in place of a whole clip that was joined into the stream, whose time codes start again
  while the clip after it counts on from the one before. With the zeros left out, the file is the
  join of the clips around it byte for byte, which every player shows the same.
* Zeros in place of a sequence end code between two joined sequences. The code carries no
  pictures, and with the zeros left out the file is the same join.

In the first two shapes, the group after the zeros may be open: its first B pictures predict
from the last I or P picture before them, which is now another picture than the encoder used.
The standard asks an editor to set `broken_link` in such a group, and the decoder leaves every
group with `broken_link` set unproven, but no check can see that a cut left it unset. Those B
pictures then differ from what the encoder made. Every player still decodes them the same way,
so the verdict is definite for the pictures the file shows, and the interpretation says that
stuffing was left out. Whether these pictures should get a verdict is the one place where this rule and ADR 0080
weigh the same thing differently.

Each verdict lists, as an interpretation, how many pictures were read without their stuffing and
where the packet of the first starts, so a reader of the report sees that the rule applied.

### What stays unproven

* The proof relies on the order of headers that ISO/IEC 11172-2 sets and on FFmpeg's parser
  starting each packet with the headers of its picture. User data and extensions sit after a
  header and before the next start code of their own packet, never after the last slice of a
  picture, so zeros at the end of a packet do not stand in for them.
* A whole picture missing from a stream with no zeros in its place, the gap that
  [ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md) records for MPEG-2 and other
  codecs and [issue 12](https://github.com/martinfrancois/seizurecheck/issues/12) is about. This rule
  looks at the groups only where a packet ends in zero bytes, so a file without them is read as
  before.

### MPEG-2 is not covered

FFmpeg runs the same check in the decoder it shares between MPEG-1 and MPEG-2, and
constant-bit-rate MPEG-2 is full of zero stuffing. FFmpeg 8.1.3's own DVD-style MPEG-2 encoding
of a flat picture stuffs 98 of 100 pictures, and seizurecheck refuses it before and after this
change. MPEG-2 makes group headers optional (ISO/IEC 13818-2), so the proof above does not carry
over as it is.
[Issue 98, constant-bit-rate MPEG-2 with zero stuffing gets no
verdict](https://github.com/martinfrancois/seizurecheck/issues/98) holds the measurement. The same
measurement shows that a constant-bit-rate MPEG-1 file stays refused: its last picture is
stuffed, and the last group is never proven.

No analysis version goes up: a file the rule changes got no verdict before, so no verdict that
existed changes ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because `dog-cart-1947-4x3.mpg` gets a verdict. Its stuffing ends three groups, and each
  next group's time code is 15 pictures on, as the group's 15 pictures need. It passes the
  broadcast rule sets and NHK/JBA and fails WCAG 2.3.1 and the Trace proposal on the turning
  spokes of the cart's wheel, which is motion
  ([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)).
* Good, because a set bit anywhere after the last macroblock is still damage. The cut stops
  after the last byte with a set bit, so FFmpeg counts that bit among the ones left and reports
  `end mismatch`.
* Good, because zeros in place of a picture, of two, of the first or last picture of a group, of
  a whole group, or of the last picture of the stream reach FFmpeg as before and are refused.
  Zeros in place of a slice are still found by FFmpeg: in place of the last slice, the zeros are
  left out and FFmpeg reads the slice before past its end (`overread`); in place of other slices,
  FFmpeg's error concealment logs `Warning MVs not available` at error level for the rows
  without data. That second message depends on how FFmpeg conceals, so a new FFmpeg version needs
  the fixture checked again. Since
  [ADR 0299](0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md)
  the decoder keeps FFmpeg's motion vector table, so the concealment no longer logs that
  message, and `explode` fails the packet instead.
* Good, because a file whose zero bytes are not shown to be stuffing decodes as it did before
  the rule, refused or not, and `bitstream` stays on for MPEG-1 with all its other checks.
* Good, because every verdict on a file with stuffing left out says so, with the count and the
  byte where the first packet starts (`zero-stuffing-left-out`).
* Bad, because stuffing in the last group of a stream still refuses the file, which covers every
  constant-bit-rate MPEG-1 file, and MPEG-2 is refused as a whole
  ([issue 98](https://github.com/martinfrancois/seizurecheck/issues/98)).
* Bad, because stuffing before a group header without a sequence header still refuses the file,
  so a stream whose encoder writes its sequence header only once gets no verdict if it stuffs at
  the end of a group.
* Bad, because the decoder holds back up to a group of packets, at most 1,024, in memory.
* Bad, because a picture whose last macroblock ends in two or more zero bits that fall into a
  zero byte, followed by 3 or more zero bytes of stuffing, is still refused: the cut takes bits of
  the macroblock, and FFmpeg reads past the end. Such a file was refused before too.
* Bad, because the decoder now reads MPEG-1 start codes, group headers and picture headers
  itself, next to FFmpeg. The rule depends on FFmpeg's parser ending a packet where the next
  picture's headers begin, which the fixtures and the clip show for FFmpeg 9.0.2.

### Confirmation

`crates/seizurecheck-decode/src/stuffing.rs` holds the rule and its unit tests: the length on both
sides of 3 zero bytes and of a last set bit; a group that the next group confirms, decided only
when it ends, and one that is one picture off either way; temporal references with a gap, a
repeat, or not from 0, in and out of the order the pictures are shown, a forbidden or reserved
coding type, and a group of 1,024 packets against one of 1,025; a drop-frame time code
and a broken link in the group and in the next one; a rate that changes between groups; a
picture outside any group; reserved picture rates; a group header, user data or a sequence
header in the packet after the zero bytes; a time code that wraps against the same count an hour
earlier; 29.97 pictures per second counted as 30; the last group; a group without zero bytes
that is not decided; and held packets that wait for their group, keep their order, and go whole
when it is not shown complete or when the stream ends.

`crates/seizurecheck-decode/tests/decode/stuffing.rs` decodes the fixtures, copies of `mpeg1.m1v`
with three groups of three, four and two pictures, B pictures and two slices each, made by
`generate.sh`: `mpeg1-zero-stuffing-after-the-last-slice.m1v` and
`mpeg1-zero-stuffing-in-the-middle-of-a-group.m1v` decode to the pictures and times of
`mpeg1.m1v`; the two `unproven-` fixtures with stuffing in the last group, the two with set bits
in the stuffing, the six `damaged-zeros-for-` fixtures for pictures and a whole group, the one
for a sequence header, the one for a picture a B picture is shown before, with the time code set
to match, and the two for a slice are refused with FFmpeg's message.
`digests.txt` pins the three that decode to one digest and the others to `refused`. The same
file decodes `mpeg1-joined.m1v`, two encodings joined, and the two `accepted-` fixtures, which
have zeros in place of a clip joined between them or of a sequence end code, to the same pictures
and times, and checks the decoder's note of the stuffing left out. `digests.txt` pins those
three to one digest, and the fixture with zeros in place of the last picture of a group of I and
P pictures and the time code set to match, which decodes to five pictures, to its own. In the
command line, `decoder.rs` tests the words of the interpretation and
`tests/reports.rs` finds it in every verdict of the JSON report.

## Pros and Cons of the Options

### Leave the zero bytes out where the groups of pictures show that no picture is missing

The decoder would shorten an MPEG-1 packet that ends in zero stuffing after a slice only when the
groups of pictures around it count every picture, as the Decision Outcome describes.

* Good, because FFmpeg decodes the slice in full and its check still runs on what is left.
* Good, because a picture lost where the zeros are changes the count, and the packet reaches
  FFmpeg whole, which refuses it.
* Bad, because the last group of a stream cannot be checked, so stuffing there still refuses the
  file.
* Bad, because it is code that reads MPEG-1 headers and holds packets back, which FFmpeg
  otherwise does alone.

### Leave the zero bytes at the end of an MPEG-1 packet out without a further check

The first version of this change: the decoder would shorten the packet and send it on.

* Good, because it is the smallest change, and every packet it changes was refused before.
* Bad, because a picture overwritten with zeros becomes stuffing, and the file gets a verdict on
  the pictures that are left. The review of the change found that with a fixture.

### Ignore the `end mismatch` message when the bits left are zero

The decoder would read FFmpeg's message and let it pass when the value it prints is zero.

* Good, because the packets stay as they are.
* Bad, because FFmpeg returns an error for the slice and conceals it before it logs, so the frame
  would hold concealed pixels, not the ones the encoder wrote.
* Bad, because the message shows at most 23 of the bits, and the rest would go unchecked.

### Turn off `bitstream` for MPEG-1

The decoder would open MPEG-1 decoders without that error detection and keep it for every other
codec.

* Good, because it is one option in one place.
* Bad, because `bitstream` turns on other checks in the MPEG-1 decoder too, and a damaged MPEG-1
  file that only they find would get a verdict.
* Bad, because without it FFmpeg checks only the first 23 bits after the last macroblock, and a
  picture overwritten with zeros would pass.

### Keep refusing such files

The decoder would stay as ADR 0080 left it, and the clip would keep getting no verdict.

* Good, because it needs no code.
* Bad, because a file that follows the standard gets no verdict, and the clip in the reference
  set shows that encoders write it.

## More Information

Measured on 2026-11-15 on the clip's video stream, read slice by slice: the last slice of
pictures 59, 74 and 119 in decoding order ends with 2,599, 5,889 and 2,662 zero bits after its
last set bit. FFmpeg 8.1.3 with `-err_detect bitstream` reports `end mismatch` on exactly these
three slices, with left counts one lower: the first zero bit after each last set bit belongs to
the macroblock. Each of the three pictures is the last of its group of 15, and the group time
codes of the clip count 15 pictures from one group to the next. A first version of the cut left
out every zero byte at the end of a packet and refused the clip at frame 18 with `left=-1`, which
is why the byte after a last set bit stays.

No maintained Rust crate reads these headers: the only one found on crates.io that parses MPEG-1
video, `oxideav-mpeg12video`, has 3 stars on GitHub, below the project's bar of 100.

The check is in `libavcodec/mpeg12dec.c` of FFmpeg 9.0.2, in `mpeg_decode_slice`.

Look at this again when FFmpeg's pinned version changes, when
[issue 98](https://github.com/martinfrancois/seizurecheck/issues/98) is decided, and when a
file turns up that this rule refuses although it decodes cleanly otherwise.
