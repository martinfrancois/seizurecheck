---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# MPEG video gets a verdict only inside a set seizurecheck reads itself

Narrowed by
[ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md),
which changes what may follow the last slice of a picture (4 or more zero bytes that the order
the pictures are shown in proves to be stuffing, in MPEG-2 too), puts 4 or more zero bytes after
a header, an extension or user data, as many between two slices as the headers of a picture
take, and a set bit after 23 zero bits in a slice or in user data outside the set, and runs
FFmpeg's decoder without the error detection `bitstream`, and by
[ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md),
which reads a stream that starts inside a sequence from its first sequence header on, reads a
first packet without a sequence header with the decoder configuration only when the container
stores it, and leaves out a last picture that stops before its last macroblock row, and by
[ADR 0299](0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md),
which checks the `closed_gop` mark through FFmpeg's motion vectors in place of taking it at its
word, refuses a stream whose mark is false for a B picture it decodes before its second I or P
picture, and drops the interpretation `closed-gop-flag-taken-at-its-word`, and by
[ADR 0307](0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md),
which puts a frame coded as two field pictures inside the set when one packet holds both and
the second is the other field of the same frame.

## Context and Problem Statement

FFmpeg's MPEG-1 and MPEG-2 video decoder accepts many streams the standards do not allow. It
decodes some of them, without an error, to pictures that no decoder following the standards
shows. A verdict on such pictures says nothing about what a viewer sees.

[ADR 0172](0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md),
[ADR 0174](0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md) and
[ADR 0185](0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md)
each added refusals for layouts found that way. The reviews of ADR 0185 took six rounds, and
each round found another layout. Five were still open when this record was written:

* a picture of an MPEG-2 stream with an odd number of macroblock rows can lose its last row
  without an error ([issue 106](https://github.com/martinfrancois/seizurecheck/issues/106));
* a group of pictures without its I picture is predicted from the group before
  ([issue 107](https://github.com/martinfrancois/seizurecheck/issues/107));
* FFmpeg applies a quant matrix extension that stands before the first picture header
  ([issue 116](https://github.com/martinfrancois/seizurecheck/issues/116));
* FFmpeg reads extension data in an MPEG-1 stream as MPEG-2 extensions
  ([issue 117](https://github.com/martinfrancois/seizurecheck/issues/117));
* a frame with only one field picture, stored one field for each Matroska packet, gets a
  verdict ([issue 118](https://github.com/martinfrancois/seizurecheck/issues/118)).

A list of refusals has no end, because nothing bounds what FFmpeg accepts. The list also sat
in the wrong place: seizurecheck found what it knew to be wrong and passed everything else.

The messages had a second fault. Every refusal said "the file is damaged", also for a stream
the standards allow and seizurecheck does not read
([issue 115](https://github.com/martinfrancois/seizurecheck/issues/115)). A refusal of a file
seizurecheck cannot open named the file twice, and a refusal at a frame counted frames from 0
([issue 126](https://github.com/martinfrancois/seizurecheck/issues/126)).

## Decision Drivers

* Wrong pictures with a verdict is the worst thing this tool can do
  ([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)).
  No verdict for a stream the standards allow is the lesser error.
* The streams ordinary encoders and muxers write keep their verdicts: FFmpeg's encoders, DVD
  and broadcast streams, program and transport streams, Matroska, MP4 and AVI.
* A reviewer can check a closed set element by element. An open list of refusals can only be
  attacked.
* A refusal says what seizurecheck found in words a user can act on.
* Reading the stream must not make the analysis measurably slower.

## Considered Options

* A closed set that seizurecheck reads itself, down to the start of every slice
* Go on adding refusals to the list
* Read the macroblock layer too
* Compare FFmpeg's pictures with a second decoder in every run
* Give MPEG-1 and MPEG-2 video no verdict at all

## Decision Outcome

Chosen option: "A closed set that seizurecheck reads itself, down to the start of every slice",
because it turns the question around. A stream gets a verdict only when seizurecheck has read every
start code of it, every header and extension, and the start of every slice, and has found each
inside a stated set. Everything else gets no verdict, whether or not anyone has thought of it.
What stays FFmpeg's alone is the macroblock layer, and there FFmpeg reports what it cannot
decode.

`Syntax` in `crates/seizurecheck-decode/src/mpeg_video.rs` is the parser. It replaces the list of
refusals that `crates/seizurecheck-decode/src/stuffing.rs` held. `HeldPackets` in `stuffing.rs`
still holds packets back for the stuffing rule of ADR 0172 and the end codes of ADR 0174, on
what the parser read.

"M2" below is ISO/IEC 13818-2 and "M1" is ISO/IEC 11172-2, cited by clause. FFmpeg names are
from `libavcodec/mpeg12dec.c` of FFmpeg 9.0.2.

### The set

A stream is inside the set when all of the following hold. Each row that refuses says why.

#### Start codes (M2 table 6-1)

| Code | Element | In the set | Reason |
|---|---|---|---|
| 00 | picture start code | yes | |
| 01 to AF | slice start codes | yes | |
| B2 | user data | yes, where the order has it | it carries no picture data, except the mark below |
| B3 | sequence header | yes | |
| B4 | sequence error code | no, refused as damage | a transport puts it where it lost data, M2 6.3.1. FFmpeg skips it |
| B5 | extension start code | in MPEG-2 by its identifier, never in MPEG-1 | M1 2.4.2.1 reserves it. FFmpeg decodes what follows a sequence extension as MPEG-2 wherever it stands ([issue 117](https://github.com/martinfrancois/seizurecheck/issues/117)) |
| B7 | sequence end code | as the last 4 bytes of a packet, after the last slice | ADR 0174. FFmpeg reads past a code anywhere else |
| B8 | group start code | yes | |
| B0, B1, B6 | reserved | no | no meaning in either standard. FFmpeg skips them without a word, so a stream can hide bytes there |
| B9 to FF | system start codes | no | they belong to the program and transport streams, which the demuxer has taken apart before |

#### Order (M2 6.2.2, M1 2.4.2.2)

* The stream's first packet, or the decoder configuration the container stores, starts with a
  sequence header. A stream that starts inside a sequence or inside a picture has pictures
  FFmpeg leaves out or decodes without the sequence's settings.
* MPEG-2: a sequence extension follows each sequence header at once. A sequence display
  extension, at most one, and user data may follow it. MPEG-1: user data may follow the
  sequence header.
* A group of pictures header may follow, with user data after it. An extension after a group
  header is refused: M2 6.2.2.2 has none there, and FFmpeg applies a sequence, quant matrix or
  picture coding extension it finds there
  ([issue 116](https://github.com/martinfrancois/seizurecheck/issues/116)).
* Then one picture. MPEG-2: the picture header, at once its picture coding extension, then a
  quant matrix extension, a copyright extension and a picture display extension, at most one of
  each, and user data, then the slices. MPEG-1: the picture header, user data, the slices.
* An MPEG-1 picture needs a group header between it and the last sequence header, M1 2.4.2.2. An
  MPEG-2 picture does not, M2 6.2.2.
* After the first slice of a picture only slices follow, and then at most a sequence end code.
  User data or an extension between or after slices has no place in M2 6.2.3, and FFmpeg applies
  a quant matrix extension between slices to the rest of the picture.

#### One picture in each packet

A packet holds, in this order: a sequence header with what follows it or none, a group header
with its user data or none, one whole picture, then zero bytes, a sequence end code, both or
neither. FFmpeg keeps its place in the syntax for one packet only (`decode_chunks`), so a picture
in two packets or two pictures in one decode differently than the stream read whole. FFmpeg's
parser cuts the packets of elementary, program and transport streams this way, and the muxers of
Matroska, MP4 and AVI store one picture for each packet.

Zero bytes before the first start code of a packet are in the set only in the stream's first
packet and in the decoder configuration, where nothing stands before them. Before a later packet
they follow the last slice of the picture before, and seizurecheck does not follow stuffing across
packets.

The decoder configuration holds one sequence header with what follows it, then a group header or
nothing. Its values are the stream's first. FFmpeg decodes the configuration before the first
packet. FFmpeg's demuxers cut the configuration at the first user data, so a sequence display
extension that follows user data is missing from it, and the first sequence header in a packet
may add one.

A group header in the configuration is the group of the first picture when the first packet
starts with a group header of its own or with the picture. A first packet that starts with a
sequence header and no group header is outside the set: the syntax has no sequence header
between a group header and its first picture, FFmpeg keeps `closed_gop` of the configuration's
group header there, and seizurecheck would lose its `broken_link`.

#### The container's codec tag

FFmpeg's decoder reads the codec tag of the container, such as the four characters of an AVI
file, and leaves the standards for three of them (`libavcodec/mpeg12dec.c`). For `VCR2` it swaps
the two chroma planes of every picture, so red turns blue. For `VCR2` and `BW10` it returns the
pictures in the order they are coded. For `SLIF` it reads the first slices of a picture another
way. A stream with one of these tags, in capital or small letters, is outside the set. For a
fourth tag, `AVmp`, the decoder passes over a picture start code in the decoder configuration,
and a configuration with a picture is outside the set under any tag. The decoder reads the tag
nowhere else, so every other tag decodes as the standards say.

#### Sequence header, sequence extension, sequence display extension (M2 6.2.2.1 to 6.2.2.4)

| Field | In the set | Reason |
|---|---|---|
| horizontal and vertical size | 1 to 4,095, and at most 175 macroblock rows | see "Numbers" |
| aspect ratio code | 1 to 4 in MPEG-2, 1 to 14 in MPEG-1 | M2 table 6-3, M1 2.4.3.2. The others are forbidden or reserved |
| frame rate code | 1 to 8 | M2 table 6-4. FFmpeg decodes most other codes at a rate it makes up, with a warning only, and the frame times would rest on it |
| bit rate, VBV buffer size, constrained parameters flag | any | no effect on pictures |
| marker bit | 1 | a 0 means these bytes are no sequence header. FFmpeg logs a warning only |
| the two quantiser matrices | no value 0 | M2 6.3.11. The first intra value need not be 8: no decoder uses it |
| bits after the last field | zero bits up to the next start code | set bits there are data seizurecheck does not read |
| sequence extension, MPEG-2 | required after every sequence header | it is what makes a stream MPEG-2 |
| profile and level | any | the set bounds what is decoded, not the profile |
| progressive sequence | both | |
| chroma format | 4:2:0 and 4:2:2 | FFmpeg reads the reserved code 0 as 4:2:0 with a warning only. No ordinary file and no sample of FFmpeg's test suite is 4:4:4, so nothing shows FFmpeg's 4:4:4 pictures right |
| size extensions | 0 | see "Numbers" |
| bit rate and VBV buffer size extensions | any | no effect on pictures |
| low delay | both. A B picture in such a sequence is refused | M2 6.3.5 has no B pictures there, and FFmpeg shows them in another order |
| frame rate extension | 0 | no ordinary file has one, so the frame times would rest on a path nothing checks |
| sequence display extension | at most one, marker bit 1 | it carries no picture data |
| sequence scalable extension | no | a scalable stream needs a second layer, and FFmpeg decodes the base layer alone |

A later sequence header of the stream keeps the values of the first, all but its quantiser
matrices, M2 6.1.1.6, with the same bytes in its sequence extension and its display extension.
ADR 0185 let a repeat leave out the display extension. This record does not: no ordinary file
does it, and a stream that drops it is closer to a join of two streams than to a repeat. After a
sequence end code the sequence header with its extensions equals the one before the code byte
for byte, matrices included, as ADR 0174 asks.

#### Group of pictures header (M2 6.2.2.6)

| Field | In the set | Reason |
|---|---|---|
| time code, drop frame flag | any, marker bit 1 | the stuffing rule of ADR 0172 counts with it |
| closed GOP | both | see "B pictures at the start of the stream" |
| broken link | both. B pictures between the group's I picture and its next I or P picture are refused, but for the ones FFmpeg leaves out at the start of the stream | M2 6.3.8: the picture they predict from is gone and a decoder should not show them. FFmpeg decodes and shows them. At the start of the stream it leaves them out, see "B pictures at the start of the stream" |
| the first picture after the header | an I picture | M2 6.1.1.7. FFmpeg predicts a P picture there from whatever picture it holds ([issue 107](https://github.com/martinfrancois/seizurecheck/issues/107)) |

#### Picture header and its extensions (M2 6.2.3, M1 2.4.2.5)

| Field | In the set | Reason |
|---|---|---|
| temporal reference, VBV delay | any | |
| picture coding type | I, P, B | 0 and 5 to 7 are forbidden or reserved. FFmpeg does not decode the D pictures of MPEG-1 |
| full pel vectors | 0 | no ordinary file and no sample of FFmpeg's test suite has them, so nothing shows FFmpeg's pictures right |
| f codes of the picture header | 1 to 7 in MPEG-1, 7 in MPEG-2 | M1 2.4.3.4, M2 6.3.9 |
| extra picture information | none | M2 6.3.9 reserves it |
| the first picture of the stream, and of a sequence after a sequence end code | an I picture | a P or B picture predicts from pictures the file does not hold |
| a B picture right after a sequence header | no | M2 6.1.1.6: a repeated header stands before an I or a P picture |
| picture coding extension, MPEG-2 | required after every picture header | |
| f codes of the extension | 1 to 9, and 15 only for vectors the picture type does not use | M2 6.3.10 and table 7-8. FFmpeg reads 0 as 1 |
| intra DC precision | 8, 9, 10 bits | 11 bits is High profile only. The one sample of FFmpeg's test suite with it has field pictures |
| picture structure | frame | field pictures are refused by name ([issue 104](https://github.com/martinfrancois/seizurecheck/issues/104) stays open). The code 0 is reserved |
| top field first, repeat first field, frame pred frame DCT, progressive frame | the combinations M2 6.3.10 allows | an interlaced frame is not in a progressive sequence and repeats no field, a progressive frame predicts by frame, and a progressive sequence states a field order only with a repeated frame. The frame times rest on these flags |
| concealment motion vectors | both | FFmpeg reads the vectors and does not use them, as a decoder without errors does |
| q scale type, intra VLC format, alternate scan, chroma 4:2:0 type | any | DVD and broadcast encoders use them |
| composite display flag with its 20 bits | any | no effect on pictures. seizurecheck reads the bits to find the end of the extension |
| quant matrix extension | no value 0, no chroma matrix in a 4:2:0 stream | M2 6.3.11. FFmpeg would use a chroma matrix for 4:2:0 chroma |
| copyright extension, picture display extension | marker bits 1, the length their fields give | they carry no picture data |
| picture spatial and temporal scalable extensions | no | scalable |
| any other extension identifier | no | reserved, camera parameters, ITU-T. FFmpeg ignores them, so a stream can hide bytes there |

#### Slices (M2 6.2.4, M1 2.4.2.6)

seizurecheck reads the start of every slice: its row from the start code, the quantiser scale code,
the extra information, and the first macroblock address increment of M2 table B.1 with its
escapes. That gives the macroblock the slice starts at.

* The row is inside the picture, and the quantiser scale code is not 0, M2 6.3.16.
* The first slice starts at the first macroblock of the picture.
* Each slice starts after the start of the slice before it, in raster order. A slice written
  twice hides a missing one from FFmpeg, which counts the macroblocks it decodes and not which.
* MPEG-2: every macroblock row has a slice that starts at its first macroblock, and the last
  slice is on the last row, M2 6.1.2. FFmpeg lets the last row of a picture with an odd number
  of rows go missing
  ([issue 106](https://github.com/martinfrancois/seizurecheck/issues/106)).
* MPEG-1: a slice may go on into the next rows, M1 2.4.1, so seizurecheck cannot tell from the
  starts that the last rows are coded. FFmpeg reports that, see "FFmpeg's count as a second
  check".
* Macroblock stuffing before the first address increment is in the set for MPEG-1, which has
  it, M1 2.4.2.7. MPEG-2 has none, and FFmpeg reads it there all the same.
* Several slices on one row are in the set, M2 6.1.2. Sony's IMX writes one for each macroblock.

#### Zero bytes after the last slice

Fewer than 3 zero bytes stay in the packet for FFmpeg to judge. 3 or more are stuffing only when
the rule of ADR 0172 shows it, and that rule covers MPEG-1 only. seizurecheck refuses every other
packet with such zeros itself, with a message that says the stream does not show them to be
stuffing. ADR 0172 sent such a packet to FFmpeg whole. FFmpeg refuses zeros after a slice that
ends a picture ("end mismatch"). Zeros in place of the last rows of a picture follow a slice
that does not end it, and there only FFmpeg's count of undecoded macroblocks notices, which is
where [issue 106](https://github.com/martinfrancois/seizurecheck/issues/106) found a hole.
[Issue 98](https://github.com/martinfrancois/seizurecheck/issues/98) is about a proof for MPEG-2.

#### The mark of one encoder

User data that holds `\0TMPGEXS\0` at one of the first 20 positions after its start code is
refused by name, in a packet and in the decoder configuration. The syntax is legal, but FFmpeg
then decodes every picture with a workaround for that encoder (`mpeg_decode_user_data`), as
ADR 0185 found.

### Numbers

* **175 macroblock rows.** The slice start codes 01 to AF name 175 rows. A taller MPEG-2
  picture carries `slice_vertical_position_extension` in every slice, M2 6.2.4, which seizurecheck
  does not read, and an MPEG-1 picture cannot name a lower row at all. The standard asks for the
  extension above 2,800 lines, and FFmpeg reads it above 175 rows (`mpeg_decode_slice`). The two
  differ for an interlaced sequence of 2,785 to 2,800 lines, whose rows count in pairs. 175 rows
  is inside both.
* **4,095 pixels.** The sequence header gives each size 12 bits. More needs the size extensions
  of the sequence extension, which are refused: such a picture is wider than 4,095 pixels or
  taller than 175 rows.
* **3 zero bytes.** The longest run of zero bits a macroblock can end in is 11, and FFmpeg
  accepts 8 bits after the last macroblock of a picture with the error detection `bitstream`. 3
  zero bytes are more than both together, so FFmpeg refuses such a packet as it is, whatever its
  last macroblock. ADR 0172 has the derivation.
* **20 positions.** FFmpeg compares the encoder mark at the first 20 positions of user data.
* **1,024 pictures.** The temporal reference has 10 bits, so a group with more pictures cannot
  number them, and the stuffing rule of ADR 0172 holds back no more packets than that.
* **Frame rate codes 1 to 8, aspect ratio codes 1 to 4 and 1 to 14, f codes 1 to 9 and 1 to 7,
  the 33 address increments with an escape of 33.** They are the codes the tables of the two
  standards give a meaning.

### B pictures at the start of the stream

A stream can start with an I picture that B pictures follow, before its second I or P picture.
In the order they are shown these B pictures come first, and they predict from the I picture
and, in an open group, from a picture before it that the file does not hold.

FFmpeg decides by the `closed_gop` flag of the last group header:

* Not set, an open group. FFmpeg leaves the B pictures out (`decode_chunks`, "Skipping B slice
  due to open GOP"). seizurecheck analyses the stream without them and adds no note, as before this
  record: a decoder that starts at this point does not have the picture they predict from.
* Set. FFmpeg decodes them with a grey frame in place of the missing picture. When the flag is
  true, the B pictures predict backward only (M2 6.3.8) and the grey frame is never read.

seizurecheck takes the flag at its word, and every verdict on such a stream lists the interpretation
`closed-gop-flag-taken-at-its-word` with the number of pictures. The reasons:

* A stream whose flag is true shows the same pictures in every decoder that follows the
  standards.
* A stream whose flag lies does not conform, and no decoder's output is defined for it. ADR 0172
  accepts the same limit for an open group after a cut.
* seizurecheck does not read the macroblock layer, so it cannot check the flag.
* Only the B pictures before the second I or P picture of the stream are concerned. Every later
  B picture has both its pictures decoded. After a sequence end code seizurecheck refuses a B
  picture in that place, as ADR 0174 decided, because FFmpeg still holds a picture from before
  the code.
* Refusing these streams would cost ordinary broadcast material. The XDCAM HD422 sample of
  FFmpeg's test suite starts this way.

The class of the interpretation under
[ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md) is "not evaluated", like
every interpretation of the decoder: its lenient reading needs the file decoded again.

A later check would read the prediction type of each macroblock of those pictures and refuse the
stream when one predicts forward. That takes one of two things. A reader of the whole macroblock
layer finds where each macroblock ends, with its vectors, coded block pattern and coefficients,
which is most of a decoder. Or seizurecheck takes the motion vectors FFmpeg can export for a frame
(`AV_CODEC_EXPORT_DATA_MVS`), whose `source` field says past or future, after showing that the
export covers every macroblock, skipped ones included.

### FFmpeg's count as a second check

The decoder sets the error detection `explode` for MPEG-1 and MPEG-2 video, and for no other
codec. With it `decode_chunks` returns an error for a packet when FFmpeg's error concealment
counted a macroblock that no slice decoded. Without it FFmpeg conceals the macroblocks. It logs
that at error level in most cases, which
[ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md) turns into a refusal, and stays
silent in three: when a slice written twice makes up the count, for field pictures, and for the
last row of an MPEG-2 picture with an odd number of rows. The parser refuses all three layouts
itself, so `explode` is a second check on the same thing, and the only check for the last slices
of an MPEG-1 picture.

MPEG-1 and MPEG-2 video decodes on one thread
([ADR 0083](0083-decoders-run-bit-exact-with-frame-threads.md) allows frame
threads only, and this decoder has none), so FFmpeg also checks at each slice start that the
macroblock before it was decoded (`ff_er_add_slice`).

No pinned fixture digest, no clip of the real footage and no other codec's result moved with the
switch.

### FFmpeg must find the start codes seizurecheck read

seizurecheck takes every `00 00 01` on a byte boundary for a start code, as the standards do: no
other part of a stream may hold those bytes. FFmpeg looks for the next start code only after the
bytes its slice decoder used. That decoder reads through what the standards forbid, such as a
coefficient escape with the level 0 (M2 7.2.2.3), whose zero bits and the escape after it can
form a start code. A stream can so hold a start code that seizurecheck reads as the start of a slice
and FFmpeg as coefficients. The order of the slice starts is then right for seizurecheck, FFmpeg
decodes every macroblock and reports nothing, and libmpeg2 shows another picture: a review of
this record built such a stream.

seizurecheck does not read macroblocks, so it asks FFmpeg. With `startcode` in its `debug` option,
the decoder logs every start code it finds in a packet, with its place (`decode_chunks`).
seizurecheck lists the start codes of each packet it sends, puts FFmpeg's lines together packet by
packet, and refuses the stream when a packet FFmpeg read does not have the start codes of a
packet sent (`crates/seizurecheck-decode/src/mpeg_start_codes.rs`). FFmpeg's decoder reads a packet
to its end before it returns a picture or asks for the next packet, and it reads the packets in
the order sent. So seizurecheck compares after every call of the decoder: the lines must be those of
the oldest packet not yet found, and no packet sent may be left without its lines. A picture is
handed on only after the start codes of its packet were found, also when a check stops before
the end of the file. The lines of the decoder configuration, which FFmpeg reads before the first
packet, are the one thing let through without a packet, or in front of a packet's lines.
At the end of a packet FFmpeg also takes the last four bytes for a start code when they are
`00 00 00` and any byte, as zero stuffing is, and logs them. seizurecheck counts those as FFmpeg
does. The check also needs a decoder without threads: slice threads log every `00 00 01`, and
frame threads read packets ahead. seizurecheck asks for frame threads only (ADR 0083), and this
decoder has none.
The check rests on the wording of a debug line of the FFmpeg version the build pins. A line of
that format that seizurecheck cannot read is an error, and a build whose FFmpeg logs no such lines
refuses every MPEG file, so the check cannot pass without its evidence.

### What stays FFmpeg's

* The macroblock layer: addresses, types, vectors, coefficients. FFmpeg reports a macroblock it
  cannot decode ("ac-tex damaged", "mb incr damaged", "invalid mb type", "slice mismatch",
  "overread", "end mismatch") at error level, and ADR 0080 ends the decoding there.
* That every macroblock is decoded once. Four checks hold it together: seizurecheck's order of the
  slice starts, FFmpeg's check of the macroblock before each slice start, FFmpeg's count of
  undecoded macroblocks with `explode`, and the comparison of the start codes FFmpeg found with
  the ones seizurecheck read.
* What FFmpeg accepts inside a macroblock against the standards and without a start code in it,
  such as a coefficient escape with the level 0 alone. Another decoder may read such data another
  way, and seizurecheck does not see it
  ([issue 145](https://github.com/martinfrancois/seizurecheck/issues/145)).
* The range of the coefficients. The standards saturate each coefficient to -2,048 to 2,047
  after inverse quantisation (M2 7.4.3), and FFmpeg's block decoders do not. A level whose
  product with the quantiser scale and the matrix value is far over that range overflows
  FFmpeg's inverse transform, and the block comes out as other pixels than libmpeg2 shows,
  without an error. Such a stream is legal, and seizurecheck gives it a verdict, as it did before
  this record. An ordinary encoder writes no coefficient over the range but by rounding. A file
  built for the purpose can hold a block that a player shows white and seizurecheck analyses as
  black. Closing that takes reading every coefficient or another FFmpeg:
  [issue 145](https://github.com/martinfrancois/seizurecheck/issues/145) has the measurement
  and the ways.
* Motion compensation and the inverse transform. FFmpeg's own tests cover them, and
  "Confirmation" compares FFmpeg's pictures with those of libmpeg2.

### Messages

`DecodeError::NotRead` is a new variant of the public error. Its message starts "seizurecheck does
not read the layout of the video", then the place, then what the stream has. `DecodeError::Damaged`
keeps "the file is damaged" for three findings of the parser: a sequence error code, an element
that ends before its last field, and a part of a picture that no slice codes (a first slice that
does not start at the first macroblock, and an MPEG-2 picture with a macroblock row that has no
slice). The profiles of MPEG-2 and MPEG-1 itself have a slice for every macroblock, so such a
picture has lost a part. For everything FFmpeg reports it stays as it was.

A message counts frames from 1: the first frame is "frame 1". `Position::frame` stays the count
of frames decoded before, from 0, for callers. A refusal of a file seizurecheck cannot open says
"cannot open the file" and leaves the path to whoever prints the error, so the command names the
file once.

### What gets no verdict that had one

These layouts got a verdict on `main` before this record and get none now. The first group is
what the open issues describe. None of the second group is in any ordinary file or sample that
was at hand.

* An MPEG-2 picture with a macroblock row that has no slice, or with a slice written twice.
* A group of pictures that starts with a P or a B picture.
* An extension after a group header, an extension start code in an MPEG-1 stream, a reserved
  or a system start code.
* A field picture in a Matroska, MP4 or AVI packet of its own. Field pictures in other files
  were refused before, through FFmpeg's log.
* A stream that ends in user data and a sequence end code. ADR 0185 sent that packet to FFmpeg
  whole at the end of the stream. User data after the last slice is outside the order now.
* A repeated sequence header without the display extension of the first.
* A packet that ends after a group header or after a sequence extension. ADR 0185 refused only
  one that ends after a sequence header.
* A decoder configuration with more than one sequence header, or with anything after its group
  header, and one with a group header before a first packet that starts with a sequence header
  and no group header.
* A stream under the codec tag `VCR2`, `BW10` or `SLIF`.
* A stream with a start code that FFmpeg reads as the data of a slice.
* Zero bytes before the first start code of a packet after the first, where the packet before
  did not take them.
* A header value outside the tables above: a reserved frame rate or aspect ratio code, chroma
  format 0 or 4:4:4, a size extension or frame rate extension, an intra DC precision of 11 bits,
  full pel vectors, a reserved f code, flags of the picture coding extension that contradict each
  other, a chroma matrix in a 4:2:0 stream, a marker bit of 0, set bits after the last field of a
  header, macroblock stuffing in MPEG-2, an MPEG-1 picture outside a group, a B picture right
  after a sequence header or in a low delay sequence, B pictures after the I picture of a group
  with a broken link.

Ordinary recordings are refused in two cases, as before, now with a message that says so: a
capture that starts inside a sequence or with a P or B picture, and one that stops inside a
picture. [Issue 133](https://github.com/martinfrancois/seizurecheck/issues/133) is about giving
them a verdict.

One layout gets a verdict that had none: a stream whose first packet carries a sequence display
extension that the decoder configuration lacks, because user data stands before it. ADR 0185
refused it as a changed sequence. "Confirmation" shows its pictures against libmpeg2.

### Analysis versions

No version moves, as in ADR 0185. The change alters no verdict that it lets stand, and the
pinned results of the fixtures, the reference set and the real footage stay the same.

### Consequences

* Good, because a layout nobody has thought of gets no verdict, where before it got one unless
  someone had listed it.
* Good, because issues 106, 107, 116, 117 and 118 close with one mechanism, and each element of
  the set has its reason and its test in one place.
* Good, because a refusal says whether the file is damaged or seizurecheck does not read it.
* Bad, because legal streams outside the set get no verdict. The largest groups are field
  pictures ([issue 104](https://github.com/martinfrancois/seizurecheck/issues/104)) and MPEG-2 with zero
  stuffing ([issue 98](https://github.com/martinfrancois/seizurecheck/issues/98)).
* Bad, because a verdict on a stream that starts with B pictures in a closed group rests on a
  flag seizurecheck does not check, and says so.
* Bad, because the set ends above the macroblocks: a stream built with coefficients over the
  range the standards saturate gets a verdict on pixels a player does not show
  ([issue 145](https://github.com/martinfrancois/seizurecheck/issues/145)).
* Bad, because the parser is about 1,700 lines that must follow FFmpeg's decoder: a new FFmpeg
  version that reads another extension or start code needs a look at the set.
* Neutral, because reading the headers and slice starts of each packet and comparing FFmpeg's
  start codes leaves decoding no slower than before, see "Confirmation".

### Confirmation

`crates/seizurecheck-decode/src/mpeg_video.rs` holds the set and a unit test for each row of the
tables above, on streams its `testing` module writes field by field.
`crates/seizurecheck-decode/src/stuffing.rs` holds the tests of the stuffing rule and of the held
packets on what the parser reads.

`crates/seizurecheck-decode/tests/decode/mpeg_set.rs`, `end_codes.rs`, `stuffing.rs` and
`refusals.rs` decode the fixtures of `generate.sh`. FFmpeg decodes each of these to the end
without an error line, and seizurecheck on `main` gave each a verdict: the last row missing, a slice
written twice, a group that starts with a P picture, a sequence extension after a group header,
an extension start code in MPEG-1, a reserved start code, and user data with a sequence end code
at the end. Two more fixtures come from the review of this record: MPEG-2 video in an AVI file
under the code `VCR2`, and a picture with a start code in the data of its slice. The tests also
pin the two messages: a stream that starts inside a sequence and a field picture are "not read",
a picture with a part that no slice codes is "damaged".
`crates/seizurecheck-decode/src/mpeg_start_codes.rs` holds the tests of the comparison with FFmpeg's
start codes.
`crates/seizurecheck-cli/tests/cli.rs` pins the whole line a user reads for both, and
`crates/seizurecheck-cli/tests/reports.rs` that a report lists the B pictures decoded on the word of
a closed group.

Measured on 2026-11-15 and 2026-11-16 with the build of this change against `main` at 8f2ff49:

* 438 streams built to mislead FFmpeg, from the reviews of ADR 0172, ADR 0174 and ADR 0185 and
  from the work on this record. 221 keep their verdict, 170 passes and 51 fails. 202 stay
  refused. 14 lose their verdict, each for a reason in the list above. 1 gains one: a
  conformance stream without its sequence end code, whose first packet has the display
  extension the decoder configuration lacks.
* 14 streams from the review of this record, which the build under review gave a verdict: 11
  AVI files under the codes `VCR2`, `BW10` and `SLIF`, 2 Matroska files with a group header
  only in the decoder configuration, and 1 stream with a start code in the data of a slice. All
  14 get no verdict. The same review wrote 112 files with FFmpeg's encoders and
  muxers under common options. 100 pass, 2 fail and 10 get no verdict, as before the review's
  changes: 8 MP4 and MOV copies of an elementary stream, whose frame times FFmpeg writes out of
  order, a D-10 file with zero stuffing
  ([issue 98](https://github.com/martinfrancois/seizurecheck/issues/98)), and a transport stream joined
  from two sequences with other parameters without an end code.
* 22 ordinary files: FFmpeg's DVD output for PAL and NTSC, a 1080i transport stream, an MPEG-1
  program stream, three interlaced and program stream fixtures and the three MPEG clips of the
  real footage, each as it is and as an elementary stream. 20 get the same exit code and the
  same report, byte for byte, from both builds. The other 2 are a transport stream cut at both
  ends, which both builds refuse.
* The 23 files with MPEG-2 video among the 2,747 samples of FFmpeg's test suite, which has no
  MPEG-1 video. 4 get a verdict, 1 more than on `main`.
  [MPEG video samples of FFmpeg's test suite](../research/mpeg-samples-of-ffmpegs-test-suite.md)
  has each sample with the reason it has no verdict.
* The luma seizurecheck decodes against the luma of libmpeg2 0.5.1, frame by frame, on 13 streams
  inside the set: 5 of FFmpeg's samples, the stream that gained a verdict, the DVD, transport
  stream and MPEG-1 outputs and the three real clips. The mean absolute difference of a frame
  pair is at most 0.09 of 255, which is the rounding of two inverse transforms. The two B
  pictures that an XDCAM HD422 sample starts with in a closed group differ by 0.02 each, like
  the frames after them.
* `cargo xtask real-footage --offline` gives the pinned results on the three MPEG clips of the
  real footage.
* Decoding 3,000 frames of 720 by 576 from FFmpeg's `mpeg2video` encoder at 4 Mbit/s in a
  program stream, with `crates/seizurecheck-decode/examples/decode_speed.rs`: 2.71 s of processor
  time with this change and 2.86 s on `main`, the lowest of 10 runs each, taken in turns on a
  machine of 24 processors at a load average of 38 to 39. That is 0.90 ms for a frame against
  0.95 ms, so the parser costs nothing that shows. The comparison with FFmpeg's start codes is
  0.04 ms of it: a build without the comparison took 2.58 s in the same turns. The twin of that
  file with zero stuffing is refused by both builds at its third frame and measures nothing
  until [issue 98](https://github.com/martinfrancois/seizurecheck/issues/98) is closed.

## Pros and Cons of the Options

### A closed set that seizurecheck reads itself, down to the start of every slice

seizurecheck parses every start code, header, extension and slice start of the stream and gives a
verdict only when each is in a stated set.

* Good, because the default is no verdict.
* Good, because the set is small enough to state in one record and to test row by row.
* Good, because the headers and slice starts are a small share of a stream's bytes, so reading
  them is cheap.
* Bad, because the macroblock layer stays outside it, so the set rests on FFmpeg reporting what
  it cannot decode there.
* Bad, because legal streams outside the set get no verdict until someone widens it with
  evidence.

### Go on adding refusals to the list

FFmpeg reads the stream as before, and seizurecheck refuses each layout that a review has shown to
give wrong pictures.

* Good, because every ordinary stream keeps its verdict without further work.
* Bad, because six rounds of review found a new layout each, and nothing says the seventh would
  not.

### Read the macroblock layer too

The parser goes on below the slice start and reads every macroblock, its vectors and its
coefficients.

* Good, because seizurecheck could then check the `closed_gop` flag and that every macroblock is
  coded once.
* Bad, because it is most of a decoder: the tables for macroblock types, vectors, coded block
  patterns and coefficients of two standards. A fault in it would refuse ordinary streams or,
  worse, agree with FFmpeg where both are wrong.
* Bad, because it reads every bit of the stream a second time.

### Compare FFmpeg's pictures with a second decoder in every run

seizurecheck decodes each MPEG stream twice, with FFmpeg and with another decoder, and gives a
verdict only when the pictures agree.

* Good, because it checks the pictures themselves.
* Bad, because two decoders round the inverse transform differently, so the comparison needs a
  tolerance, and an attack fits inside a tolerance.
* Bad, because a second decoder that is as lenient as FFmpeg agrees with it on the same wrong
  stream.
* Bad, because it doubles the decoding time and adds a dependency to every build.

### Give MPEG-1 and MPEG-2 video no verdict at all

seizurecheck refuses every file whose video stream is MPEG-1 or MPEG-2.

* Good, because no wrong picture gets a verdict.
* Bad, because DVD and broadcast material is where the standards seizurecheck checks come from.

## More Information

The clause numbers of ISO/IEC 13818-2 are those decoders cite for its syntax tables, and those of
ISO/IEC 11172-2 follow its Draft International Standard. No edition of either text is part of
this repository.

The set is narrower than it has to be in places where nothing at hand showed FFmpeg's pictures
right: 4:4:4 chroma, full pel vectors, an intra DC precision of 11 bits, a frame rate extension.
Each can join the set with a sample and a comparison against a second decoder
([issue 135](https://github.com/martinfrancois/seizurecheck/issues/135)).
[Issue 136](https://github.com/martinfrancois/seizurecheck/issues/136) is about checking the
`closed_gop` mark.
