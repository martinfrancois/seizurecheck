---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Zero stuffing is judged by the order the pictures are shown in

Narrowed by
[ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md),
which takes the zero bytes of the last packet of a stream for its end whatever the pictures left
show, and leaves out a last picture that stops before its last macroblock row where this record
refuses the file as cut short.

## Context and Problem Statement

ISO/IEC 11172-2 (MPEG-1 video, "M1" below) and ISO/IEC 13818-2 (MPEG-2 video, "M2") let an
encoder write any number of zero bytes before a start code (`next_start_code()`, M1 2.3 and
M2 5.2.3). An encoder at a constant bit rate fills each picture up to its share of the rate with
them. FFmpeg's parser joins the zero bytes to the packet of the picture before, so they follow
that picture's last slice.

A picture overwritten with zeros looks the same. So
[ADR 0172](0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md) took 3 or
more zero bytes for stuffing only in an MPEG-1 stream, and only where the next group's time code
counted the pictures of the group they are in.
[ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md) made
seizurecheck refuse every other packet with such zero bytes itself. That left three kinds of file
without a verdict, and
[issue 98, constant-bit-rate MPEG-2 with zero stuffing gets no
verdict](https://github.com/martinfrancois/seizurecheck/issues/98) is about them:

* every MPEG-2 stream with stuffing, because MPEG-2 makes group headers optional and the rule
  needs them;
* every MPEG-1 stream at a constant bit rate, because its last group has stuffing and no group
  after it counts its pictures;
* a stream whose last macroblock ends in zero bits that reach into a zero byte. ADR 0172 cut
  the zero bytes off before FFmpeg read the packet, the cut took those bits, and FFmpeg read
  past the end.

Of 21 files that FFmpeg 8.1.3's encoders wrote at a constant bit rate from moving content
(MPEG-1 and MPEG-2, with and without B pictures, open and closed groups, 4:2:2, interlaced,
29.97 pictures per second with and without a drop-frame time code, D-10, and in transport and
program streams, Matroska, AVI and MXF), seizurecheck at 237da41, the commit before this decision,
gave 3 a verdict: the three whose pictures end in fewer than 3 zero bytes.

What in a stream shows that zero bytes after a picture are stuffing, without a group header and
at the end of the stream too, and how do the zero bytes reach FFmpeg?

## Decision Drivers

* A verdict on pictures a decoder that follows the standards would show differently is the error
  to avoid. A refusal of a legal stream is the lesser one.
* A damaged file gets no verdict
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* What ordinary encoders write at a constant bit rate gets a verdict: DVD, Video CD, broadcast
  and D-10 files are made this way.
* The rule is one rule for MPEG-1 and MPEG-2, stated with its reasons, as ADR 0186 states the
  set.
* A run over part of a file is held to the same rule as a run over the whole file.
* No file that has a verdict decodes differently.

## Considered Options

* Take the zero bytes for stuffing where the pictures shown around them are numbered without a
  gap
* Carry the group count of ADR 0172 over to MPEG-2
* Take zero bytes for stuffing when they are too few to hold a picture
* Take every run of zero bytes after a slice for stuffing
* Keep refusing

## Decision Outcome

Chosen option: "Take the zero bytes for stuffing where the pictures shown around them are
numbered without a gap", because every picture of both standards carries the number the proof
needs, with or without group headers, and the number also decides the last group of a stream.
All 21 files above get a verdict with it.

### What numbers the pictures

Every picture header carries `temporal_reference`: the place of the picture in the order the
pictures are shown, counted modulo 1,024 (M1 2.4.3.4, M2 6.3.9). It starts at 0 after a group of
pictures header and counts on where a stream has none.

A decoder shows the pictures in another order than the stream stores them. It shows a B picture
as soon as it has decoded it. It shows an I or P picture when the next I or P picture comes, or
when the group or the stream ends. seizurecheck follows that order packet by packet (`Shown` in
`crates/seizurecheck-decode/src/stuffing.rs`). Each picture shown must have the reference of the
picture shown before it plus 1, or 0 for the first picture shown after a group header.

Zeros in place of a picture leave a later picture shown with a number that does not follow. So:

* When a picture is shown whose number follows, the zero bytes of every packet before the last
  packet whose picture has been shown are stuffing. A picture missing there would have been
  shown before this one.
* When a picture is shown whose number does not follow, none of the zero bytes that wait are
  shown to be stuffing, and seizurecheck refuses the file at the first of them.

At the start of a sequence without a group header no number is known to come first. B pictures
shown before the first I picture count on among themselves and decide nothing, until an I or P
picture of the sequence has been shown.

### The end of a group, of a sequence and of the stream

The numbers start again in the next group, so pictures missing at the end of a group leave no
gap. The pictures that are left must still end the group in the order they are shown: zeros in
place of `B4 B5` after `I0 P3 B1 B2 P6` leave the picture 6 shown after the picture 3. Zeros in
place of `P6 B4 B5` leave a shorter group that counts right. There seizurecheck asks the next group:

* When the next group's time code can be counted, it must be this group's plus its pictures.
  The count is the one of ADR 0172, at the picture rate rounded to whole pictures (M1 2.4.3.3,
  M2 6.3.8), and now also through a drop-frame time code at 30,000/1,001 pictures per second,
  which leaves out picture numbers 0 and 1 of each minute that is not a tenth minute.
* A time code cannot be counted when a clock cannot show it, when it has the drop-frame flag at
  another rate, when a picture of the group repeats a field or a frame (`repeat_first_field`,
  M2 6.3.10), when the next group sets `broken_link`, when the picture rate or the drop-frame
  flag changes between the two, or when it stands still, as an encoder that does not count
  writes. Then the next group must show its I picture first. No picture after the zero bytes
  then predicts from one before them, and zeros there can only hide the end of the group
  before, as the end of the stream can hide it. An open group shows B pictures first that
  predict from the last picture of the group before. If that picture is missing, every decoder
  shows them wrongly with no error, so such zero bytes are not shown to be stuffing.
* The packet after the zero bytes must not start with a group header alone. A sequence header
  comes only right before a group header in MPEG-1 (M1 2.4.2.2) and may come there in MPEG-2,
  and it can load other quantiser matrices for the pictures after it. Zero bytes before a bare
  group header can stand where one was.

At a sequence end code and at the end of the stream the pictures that wait are shown, and their
numbers decide as anywhere else. Nothing after the last picture can show that more pictures
followed it, with or without zero bytes. That holds for every stream of every codec, so zero
bytes there are read as stuffing.

seizurecheck holds back a packet with zero bytes to decide, and the packets after it, until the
decision. Inside a group that is one or two packets. seizurecheck gives up after 1,024 packets
(`MOST_PACKETS_HELD`): `temporal_reference` numbers no more pictures, and only a sequence
without a group header that starts with B pictures can wait that long. A picture reaches FFmpeg
only once its zero bytes are decided, so a run that stops early gets no frame from a packet
without proof. When a packet outside the set of ADR 0186 comes while zero bytes wait, decoding
ends at that packet with its reason: a recording at a constant bit rate that stops inside its
last picture is refused as cut short.

### Which zero bytes need the proof

4 or more after the last slice of a picture (`SHORTEST_ELEMENT`). The shortest element of a
stream is a start code alone, 4 bytes, as a sequence end code is. Fewer zero bytes cannot stand
where an element was. ADR 0172 and ADR 0186 said 3, a number that came from what FFmpeg accepts,
which no longer matters.

After a header, an extension or user data the pictures' numbers show nothing: an extension
overwritten with zeros, such as one that loads quantiser matrices, removes no picture. So 4 or
more zero bytes there put the stream outside the set of ADR 0186, with a message that says where
they stand. Fewer are stuffing, as before. User data has no fields that end it: it runs up to the
next start code and holds no 23 zero bits in a row (M2 6.3.4.1). A set bit after 23 zero bits in
user data therefore puts the stream outside the set too, because the zero bits may stand where a
start code was.
[Issue 151, MPEG video with zero stuffing after a header or an extension gets no
verdict](https://github.com/martinfrancois/seizurecheck/issues/151) is about a limit for each place.

Between two slices of a picture the numbers are not enough. Zeros from the middle of one picture
to the middle of the next leave one packet with the headers and upper slices of the first and
the lower slices of the second. FFmpeg decodes one picture out of the two halves with no error,
because every macroblock is there once. Where the proof takes zero bytes for the end of a group
or of the stream, a picture is missing; here a picture that is shown would be wrong. Such zeros
cover at least the headers of the second picture: a picture header of 8 bytes with its start
code, and in MPEG-2 a picture coding extension of 9 (`SHORTEST_PICTURE_HEADER` and
`SHORTEST_PICTURE_CODING_EXTENSION` in `crates/seizurecheck-decode/src/mpeg_video.rs`). So 17 or
more zero bytes between two slices of an MPEG-2 picture, and 8 or more in MPEG-1, put the stream
outside the set. Fewer are stuffing without proof. No other picture can have started in their
place, and a whole slice of the same picture overwritten with zeros leaves macroblocks that
FFmpeg does not decode, which its count with `explode` fails (ADR 0186). Zeros over the last
bytes of a slice are another matter, under "What the proof does not see".

### The zero bytes stay in the packet

seizurecheck no longer cuts the zero bytes off. FFmpeg reads the packet as the stream holds it, and
its MPEG-1 and MPEG-2 decoder runs with the error detection of every other decoder
(`+crccheck+bitstream+buffer`) changed by `-bitstream+compliant+explode`
(`MPEG_VIDEO_ERROR_DETECTION` in `crates/seizurecheck-decode/src/ffi/mod.rs`). FFmpeg 9.0.2 reads
`bitstream` in five places of `libavcodec/mpeg12dec.c`:

| Where | What `bitstream` fails | With `compliant` in its place |
| --- | --- | --- |
| picture header, twice | an `f_code` of 0 in an MPEG-1 P or B picture | the same: FFmpeg tests for either flag |
| sequence header, twice | a width, height or aspect ratio code of 0 | the same |
| end of the last slice (`mpeg_decode_slice`) | more than 8 bits after the last macroblock of a picture ("end mismatch") | not failed |

The fifth is what stuffing trips, and it is the only place where the two flags differ in this
decoder. Without it FFmpeg still fails a picture when the next 23 bits after its last macroblock,
or all of them if fewer are left, are not zero. It reads nothing after those 23 bits, and it
ends every other slice the same way: at 23 zero bits where a macroblock would start. seizurecheck
reads the rest itself: a set bit after 23 or more zero bits in a row in any slice of a picture
puts the stream outside the set (`FFMPEG_END_BITS`). 23 zero bits and a 1 are a start code
prefix, which no slice of a stream that follows the standards holds (M2 5.2.3). So every bit
after the last macroblock of a slice is zero up to the next start code, which is what stuffing
is.

Not cutting also ends the third kind of refusal above: no bit of a macroblock is taken away.

### What the reports say

Every verdict lists the interpretation `zero-bytes-read-as-stuffing`, with the number of pictures
that had 4 or more zero bytes after their last slice and the byte where the packet of the first
starts. It replaces `zero-stuffing-left-out`.

No analysis version goes up: no verdict that stands is altered
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)). The files that gain a
verdict had none, and the Consequences list the streams that lose the one they had.

### What the proof does not see

The proof guards against damage: a part of a file overwritten with zeros. It does not show what
an editor meant. A stream with zeros where pictures were, and with every number that is left
counting right, is a legal stream as it stands, and every decoder shows the same pictures from
it. ADR 0172 says the same of its own proof. These pass:

* Zeros in place of exactly 1,024 pictures, or a multiple, in a sequence without group headers:
  the numbers wrap and count on.
* Zeros in place of the last pictures of a group that end at a picture boundary of the order
  shown (`P6 B4 B5` above), or of whole groups after it, when the next group's time code cannot
  be counted and that group shows its I picture first, or when the time code was changed to
  count without them.
* Zeros in place of the last pictures of the last group of a sequence or of the stream.
* Zeros in place of a repeated sequence header in an MPEG-2 stream, before a picture without a
  group header. If the header loaded other quantiser matrices, the pictures after it decode
  with the old ones in every decoder. A repeated sequence header may differ from the first in
  nothing else (M2 6.1.1.6).
* Zeros in place of a group header and the I picture after it, when the group before is one I
  picture and the pictures left count on from it.

Zeros over the last bytes of a slice are not seen either, and here the pictures are not the
stream's. seizurecheck does not read macroblocks. Where the zeros stand in place of a motion code,
FFmpeg reads a code that no stream can hold, takes a vector for it without an error
(`mpeg_decode_motion`), and ends the slice at the zero bits of the next start code with every
macroblock counted. libmpeg2 decodes other pictures from such a stream. With the last one or
two bytes of 83 slices of three B pictures set to zero, three frames of a stream of 176 by 144
differ from the undamaged ones, the worst by 28 of 255 on average over its pixels, and seizurecheck
gives a verdict. One zero byte before a start code is legal stuffing, and of the 3,973 slices
of an undamaged broadcast sample that another slice follows, 468 end in one. So without
reading macroblocks the set cannot be narrowed to shut this out. It was so before this
decision.
[Issue 166, MPEG video with zeros over the end of a slice gets a verdict on other
pictures](https://github.com/martinfrancois/seizurecheck/issues/166) has the measurement and the
ways to close it.

The [helper at 4dbdfb0](https://github.com/martinfrancois/ffmpeg-decode-static/commit/4dbdfb0ad84c0266583d39d8234d3522a1f5855d)
for issues 166 and 145 changes the decoder boundary, not the stuffing proof. Its
motion patch checks all ten `mpeg_decode_motion` callers. Its coefficient patch
refuses unsupported inverse-quantisation and simple-IDCT arithmetic without
calling a legal stream damaged. Invalid motion codes and forbidden coefficient
escapes remain damage. The third patch rejects zero macroblock quantiser updates
in the intra, implicit-zero-motion and explicit-motion branches under `explode`.
Nonzero values, non-strict decoding and VCR2 retain their existing policy.

The 35 direct motion checks are now maintained in the helper, covering field,
16x8, dual-prime and concealment paths as well as frame prediction. Complete
motion streams cover frame-coded MPEG-1/2 B pictures. The quantiser correction has
36 packet/frame checks and 48 direct policy cases; consumer API and CLI tests
cover all three MPEG-2 branches with nonzero controls. Direct tests do not establish
complete-stream coverage of every mode. The forbidden zero coefficient escape in
the embedded-start-code fixture is now rejected before the start-code comparison;
that comparison remains for other mismatches.

The consumer now pins the verified release containing these patches through
`crates/seizurecheck-decode/ffmpeg-pin.toml`. Neither the patches nor these regressions
establish complete macroblock conformance. The [macroblock inventory](../research/mpeg-macroblock-checks.md)
separates the historical audit at 33c4bb04, the corrected quantiser branches,
ignored syntax and context restrictions. The stuffing
proof still cannot identify a macroblock's end independently of FFmpeg.

A fourth patch followed with
[ADR 0309](0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md): the build
also refuses dual prime outside a P picture, a picture that ends in skipped macroblocks, an
MPEG-2 intra DC below zero, an MPEG-1 DC differential of 9 bits or more and MPEG-2 macroblock
stuffing. With it every value the inventory lists as taken without a check has a test or a
stated reason, which is what issue 166 asked for. What holds after it: a stream with one of the
checked kinds of forbidden macroblock syntax gets no verdict, and a stream that breaks a rule no
row of the inventory names can still get one.

FFmpeg does not look at the bits after the last macroblock at all in three cases
(`mpeg_decode_slice`): an I picture with the shape of D-10 (4:2:2, intra DC precision 10 bits,
the non-linear quantiser scale, level 5 of profile 0), a picture whose next whole bytes are
`06 0E 2B`, the start of an MXF key, and a picture whose next whole bytes are `00 00 02 01`.
seizurecheck does not read macroblocks, so it sees a set bit there only after 23 zero bits. Every
macroblock of such a picture is decoded, and FFmpeg's count with `explode` shows it, so the
pictures are the stream's. The bits after them are no part of a picture. Before this decision
seizurecheck refused the first two cases through FFmpeg's check on 8 bits and gave the third a
verdict, as it does now.

### Consequences

* Good, because all 21 constant-bit-rate files above get a verdict, where 3 had one. libmpeg2
  0.5.1 decodes each of their 2,049 frame pairs to within 0.025 of 255 mean absolute difference
  of the luma, the rounding of two inverse transforms.
* Good, because one rule covers MPEG-1 and MPEG-2, groups and the end of the stream. The two
  fixtures with stuffing in the last group of an MPEG-1 stream decode now.
* Good, because FFmpeg decodes the packet as the stream holds it. Nothing is cut, and the
  refusal for a macroblock that ends in zero bits is gone.
* Good, because a stream at a constant bit rate that stops inside its last picture is refused
  as cut short, not for its zero bytes.
* Good, because seizurecheck now reads every bit after the last slice that FFmpeg skips, so a set
  bit far into the stuffing is refused. FFmpeg alone decodes
  `damaged-bit-late-in-the-stuffing-after-the-last-slice.m1v` without an error.
* Bad, because zero stuffing at the end of a group is refused when no sequence header follows it,
  or when the next group is open and its time code cannot be counted.
  [Issue 152, zero stuffing at the end of a group of pictures gets no verdict when the next
  group cannot confirm it](https://github.com/martinfrancois/seizurecheck/issues/152) has the
  measurement. A broadcast sample of FFmpeg's test suite has such groups.
* Bad, because 4 or more zero bytes after a header or an extension are refused, which a
  broadcast sample has after every picture coding extension
  ([issue 151, MPEG video with zero stuffing after a header or an extension gets no
  verdict](https://github.com/martinfrancois/seizurecheck/issues/151)). Before this decision
  such a stream was in the set when it had no zero bytes after a slice. Of the files measured,
  only streams built by hand lose a verdict to it.
* Bad, because 4 or more zero bytes after user data, 17 or more between two slices of an MPEG-2
  picture (8 in MPEG-1) and a set bit after 23 zero bits in a slice that is not the last or in
  user data are refused, which had a verdict before in a stream without zero bytes after a
  slice. No file measured has them. Three of the 23 samples of FFmpeg's test suite have 4 or
  more zero bytes between two slices, in runs of at most 11, and none has 4 after user data.
* Bad, because two clips at a constant bit rate joined without a sequence end code are refused
  at the join: the second clip's time code starts again and does not count the last group of
  the first.
  [Issue 163, two constant-bit-rate MPEG clips joined without a sequence end code get no
  verdict](https://github.com/martinfrancois/seizurecheck/issues/163) has the measurement.
* Bad, because a recording that stops between two pictures of its last group and ends in zero
  bytes is refused: the picture that is missing at the end leaves a gap in the numbers.
  [Issue 133, MPEG recordings cut out of a longer stream get no
  verdict](https://github.com/martinfrancois/seizurecheck/issues/133) covers it.
* Bad, because the limits under "What the proof does not see" stay.
* Bad, because the decoder holds back up to 1,024 packets in memory, as before.
* Neutral, because decoding takes the same time to within 0.01 ms a frame. See More
  Information.

### Confirmation

`crates/seizurecheck-decode/src/stuffing.rs` holds `Shown` and its unit tests: pictures numbered on
in the order shown and out of it, with and without B pictures; a gap, a repeat and a wrap at
1,024; B pictures before the first I picture of a sequence without a group header; a group
header whose time code counts, miscounts and cannot be counted, with the next group showing its
I picture or a B picture first; a drop-frame time code across a minute and a tenth minute; a
repeated field; a bare group header after zero bytes; the end of the stream and a sequence end
code; 1,024 packets held; and a packet outside the set while zero bytes wait.
`crates/seizurecheck-decode/src/mpeg_video.rs` tests 3 and 4 zero bytes after the last slice, after
a picture coding extension, after a group header and after user data; 16 and 17 zero bytes
between two slices of an MPEG-2 picture and 7 and 8 in MPEG-1; and a set bit after 22 and after
23 zero bits in the last slice, in another slice and in user data, with the run at every place
in a slice.

`crates/seizurecheck-decode/tests/decode/stuffing.rs` decodes the fixtures of `generate.sh`: the four
`mpeg1-zero-stuffing-` and the two `mpeg2-zero-stuffing-` files give the frames and times of the
stream without the zero bytes, `mpeg2-constant-bit-rate.m2v` decodes with 8 pictures counted, and
the `damaged-zeros-for-` files, the file with a late set bit and the constant-bit-rate file cut
in its last picture are refused. `mpeg2-zero-stuffing-between-two-slices.m2v` decodes with 16
zero bytes between two slices and lists no interpretation, and
`damaged-zeros-from-the-middle-of-a-picture-to-the-middle-of-the-next.m2v`, which FFmpeg decodes
to 5 frames with no error, is refused. `digests.txt` pins each. In the command line,
`decoder.rs` tests the words of the interpretation and `tests/reports.rs` finds it in every
verdict of the JSON report.

## Pros and Cons of the Options

### Take the zero bytes for stuffing where the pictures shown around them are numbered without a gap

seizurecheck follows the order in which a decoder shows the pictures and checks that each
`temporal_reference` follows the one before, as the Decision Outcome describes. The zero bytes
stay in the packet.

* Good, because the number is in every picture of MPEG-1 and MPEG-2, so the rule needs no group
  header and decides the last group.
* Good, because a missing picture inside a group shows within one or two packets, so little is
  held back.
* Bad, because the end of a group still needs the next group's time code or an I picture shown
  first, and some ordinary streams have neither.
* Bad, because it is more code that follows the stream next to FFmpeg.

### Carry the group count of ADR 0172 over to MPEG-2

The rule of ADR 0172 would stay and apply to MPEG-2 streams that have group headers: the
references of a group are 0 to n - 1 and the next group's time code is n pictures later.

* Good, because the rule and its tests exist.
* Bad, because the last group is never proven, and every stream at a constant bit rate has
  stuffing there. Both MPEG-1 files of the 21 stay refused, and so does every MPEG-2 file.
* Bad, because an MPEG-2 stream without group headers has nothing to count.
* Bad, because a group whose time code cannot be counted is refused whole, where the numbers of
  its pictures show most of what the time code shows.

### Take zero bytes for stuffing when they are too few to hold a picture

seizurecheck would compute the fewest bytes a picture of the stream can have, from its headers and
one slice for each macroblock row, and take any shorter run of zero bytes for stuffing.

* Good, because it needs no state across packets.
* Bad, because a constant-bit-rate encoder writes hundreds or thousands of zero bytes after a
  picture, more than a small picture has. In the 21 files the runs are up to 23,524 bytes long.
* Neutral, because it could decide short runs where the chosen rule cannot, such as the 36 zero
  bytes at the end of a recording cut between two pictures.

### Take every run of zero bytes after a slice for stuffing

seizurecheck would send every packet on as it is and let FFmpeg without `bitstream` decode it.

* Good, because it is the least code and refuses no legal stream.
* Bad, because a picture overwritten with zeros gets a verdict on the pictures that are left.
  The fixtures `damaged-zeros-for-a-picture-in-the-middle-of-a-group.m1v` and `.m2v` decode in
  FFmpeg with one picture fewer and no error.

### Keep refusing

MPEG-2 with stuffing and the last group of MPEG-1 would stay without a verdict.

* Good, because it needs no code.
* Bad, because DVD, Video CD, broadcast and D-10 files are written at a constant bit rate, and
  18 of 21 such files get no verdict.

## More Information

Measured on 2026-11-16 against 237da41, the commit before this decision, both with FFmpeg 9.0.2.

Streams that gain a verdict, each compared frame by frame with libmpeg2 0.5.1 where it is an
elementary stream or FFmpeg can copy one out of it: the conformance-like stream of the attack
set with a zero byte before its sequence end code, 41 stuffed twins of the streams built for the
review of ADR 0186, 14 encoder outputs of that review, a D-10 file, and `sub/scte20.ts` of
FFmpeg's test suite, which is the fifth of its 23 files with MPEG-2 video to get a verdict. The
largest mean absolute difference of a frame pair is 0.095 of 255. libmpeg2 leaves out the last
two frames of a stream, and FFmpeg leaves out the two B pictures of the open group `scte20.ts`
starts with, as ADR 0186 describes.

Of the 438 streams built to mislead FFmpeg, that one gains a verdict and none loses one. Every
other stream that 237da41 refuses is still refused.

Cost: decoding the 3,000 frames of 720 by 576 of a constant-bit-rate program stream without
stuffing takes 2.38 s of processor time with this change and 2.40 s at 237da41
(`crates/seizurecheck-decode/examples/decode_speed.rs`, median of 20 runs each, in turns, on 24
processors at a load of 15 to 19): 0.79 ms and 0.80 ms a frame. A second such stream with zero
stuffing, which 237da41 refuses at its third frame, decodes in 1.98 s: 0.66 ms a frame. The
pass over every slice for a set bit after 23 zero bits is in these times. As a plain loop over
the bytes it cost 0.02 ms a frame: the first file took 1.61 s with the loop and 1.56 s with the
last slice read alone (lowest of 30 runs each at a load of 7 to 13). So the pass skips 16 bytes
at a time where no two zero bytes follow each other. The whole analysis of the first file
takes about 143 ms of processor time a frame (426 to 446 s in four runs of both builds), of
which decoding is under 1 %.

These times are of release builds with `seizurecheck-decode` as one codegen unit.
[ADR 0184](0184-the-decode-crate-is-built-as-one-codegen-unit-in-release-builds.md) has why.

A broadcast recording went through the proof too: the first 1,544,797 bytes of
`sub/Closedcaption_rollup.m2v` of FFmpeg's test suite, which leave off the last group, where the
recording stops inside a picture. Its 9 groups carry drop-frame time codes, and 134 of its
pictures end in 4 or more zero bytes. It passes every rule set, and libmpeg2 decodes its 131
frame pairs to within 0.065 of 255.

The stuffing of the encoder: FFmpeg's `mpeg2video` at 6 Mbit/s on a 352 by 288 test picture
writes 4 or more zero bytes after 96 of 100 pictures, in runs of up to 23,524 bytes.

Look at this again when FFmpeg's pinned version changes (the five places and the 23 bits are
read from its source),
when
[issue 151, MPEG video with zero stuffing after a header or an extension gets no
verdict](https://github.com/martinfrancois/seizurecheck/issues/151) or
[issue 152, zero stuffing at the end of a group of pictures gets no verdict when the next group
cannot confirm it](https://github.com/martinfrancois/seizurecheck/issues/152) is decided, and if
seizurecheck ever reads macroblocks
([issue 145, MPEG video with very large coefficients gets a verdict on other pixels than a
player shows](https://github.com/martinfrancois/seizurecheck/issues/145)): the end of the last
macroblock would then be known, and the three cases FFmpeg does not check could be closed.
