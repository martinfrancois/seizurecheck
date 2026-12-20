---
status: accepted
date: 2026-11-30
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A frame coded as two field pictures is read when one packet holds both

Narrowed by [ADR 0414](0414-the-field-model-admits-mpeg-2-field-pictures.md): when the container
states the timing of each picture, the field model also measures the fields of frames coded as two
field pictures, taking the field order from the first coded field picture and requiring both fields
to be centered.

## Context and Problem Statement

MPEG-2 can code an interlaced frame as two field pictures, each with its own picture header,
picture coding extension and slices. Broadcast and camera material often is.
[ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md) put every
field picture outside the set of layouts seizurecheck reads, so such a file got no verdict, and
[issue 104](https://github.com/martinfrancois/seizurecheck/issues/104) asks for one.

Two things stood in the way on `main` at c1997d1 with the FFmpeg build v9.0.2-3. The parser of
seizurecheck refused a field picture by name before it read anything else of it. And FFmpeg 9.0.2,
decoded strictly as ADR 0186 does, fails every frame of two field pictures: a stream of 9 such
frames written by hand gave 9 errors. Its count of decoded macroblocks takes a slice of a field
picture for two macroblock rows of the frame, sets the count to its largest value at the last
slice of a bottom field, and its check of the picture before that count does not run for field
pictures at all. Without strict decoding FFmpeg decodes the same stream to the right frames, and
decodes a stream with a slice missing from a first field picture to other frames without logging
an error.

How can a sound stream of field pictures get a verdict on the frames a player shows, while one
that lost a part of a field picture, or a whole one, is still refused?

## Decision Drivers

* A verdict must rest on the pictures a decoder that follows ISO/IEC 13818-2 shows. A stream
  that decoders show differently gets none.
* What tells seizurecheck that the bytes after a first field picture are the second must be exact:
  its own headers, the same frame, the other field.
* Damage that FFmpeg decodes without a word must be found by seizurecheck or by a check FFmpeg runs
  when it decodes strictly.
* No stream that has a verdict may lose it or decode to other frames.
* The proofs of ADR 0183 and ADR 0198, which count pictures by packet, should stay as they are.

## Considered Options

* Read both field pictures of a packet as one frame, and have FFmpeg follow the macroblocks of each
* Decode field pictures without FFmpeg's strict check
* Count the macroblocks of a field picture in FFmpeg
* Keep refusing field pictures

## Decision Outcome

Chosen option: "Read both field pictures of a packet as one frame, and have FFmpeg follow the
macroblocks of each", because it is the only option that gives a sound stream a verdict and
still refused all 234 damaged copies that were measured.

FFmpeg's parser puts the two field pictures of a frame into one packet of an elementary, a
program or a transport stream. The parser of seizurecheck reads such a packet as one frame:

| What | Inside the set | Why |
| --- | --- | --- |
| first field picture | `picture_structure` 1 or 2, in an interlaced sequence, with `top_field_first`, `repeat_first_field` and `progressive_frame` clear | M2 6.3.10. FFmpeg gives the frame a field order and a repeated field by these flags |
| `frame_pred_frame_dct` in a field picture | 0 or 1 | the standard clears it, and `mpeg2/t.mpg` of FFmpeg's test suite sets it in all 706 field pictures. No decoder reads it there: the macroblocks of a field picture always state how they predict |
| slices of a field picture | half the macroblock rows of the frame, a slice at the first macroblock of each | as for a frame picture |
| after the slices of the first | the picture header of the second, after fewer than 17 zero bytes | 17 bytes are the headers of a picture. The proof of ADR 0183 does not reach these zero bytes: both field pictures have one temporal reference, and so has the frame at the same place of a later group |
| second field picture | its own picture header, picture coding extension, extensions, user data and slices | each field picture is a picture of the syntax, M2 6.2.3 |
| temporal reference of the second | that of the first | FFmpeg decodes two field pictures of different frames into one frame without an error |
| parity of the second | the other field | FFmpeg decodes two top fields into one frame without an error, and to other frames |
| coding type of the second | I or P after I, P after P, B after B | M2 6.1.1.4.1 |
| first frame after a sequence end code | not an I field with a P field | the P field may read the frame before the code, which FFmpeg still holds. The patch below refuses that read, but no such join was compared with other decoders |
| B frame of two field pictures before the second I or P picture of the stream | only in an open group, where FFmpeg leaves it out | in a group marked closed FFmpeg decodes it with a grey frame in place of the picture before the group. [ADR 0299](0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md) checks that mark through FFmpeg's motion vectors, and measured them for frame pictures only |
| what follows the second | zero bytes, a sequence end code, both or neither | as for a frame picture |

One `PacketFacts` stands for the frame, with the coding type of its first field picture, so the
proof of zero stuffing, the order the pictures are shown in and the times work as for frame
pictures. A frame of an I field with a P field counts as an I picture there. The proof of ADR
0183 lets zero bytes stand before a group that shows its I picture first, because no picture
after them reads one before them. That holds for such a frame while its P field reads the I
field alone, which is all the standard allows it (M2 7.6.3.5), and the patch below refuses a P
field that reads more. A packet that ends after a first field picture, or before the last macroblock row of
either, may end a recording and is then left out as ADR 0198 leaves out a frame picture cut
short. Anywhere else it is refused.

The linked FFmpeg build gets a fifth patch, `0005-follow-field-picture-macroblocks.patch` of
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static). It acts only
when FFmpeg decodes strictly, which the `ffmpeg` program does not by default:

* It follows the macroblocks of each field picture. A slice must start at the macroblock the
  slice before it ended at, and the field picture must end at its last macroblock.
* It refuses a macroblock of a P field picture that reads a picture FFmpeg made up because the
  stream holds none. FFmpeg makes up a grey frame for the P field of a first I frame without a
  word, where it logs "first frame is no keyframe" for a frame picture.
* It refuses a macroblock of the P field of an I frame that reads the field of its own parity,
  which lies in the frame before. FFmpeg decodes it without a word, and so do libmpeg2 and the
  MPEG reference decoder.
* It refuses a packet that ends with the headers of a field picture and no slice. The parser of
  seizurecheck refuses that packet before FFmpeg sees it.
* It leaves out the B pictures of an open group while the picture before the stream is made up.
  After a first frame of an I field with a P field FFmpeg otherwise decodes them from the grey
  frame, where it leaves them out after an I frame picture.

### Consequences

* Good, because streams of field pictures in elementary, program and transport streams get a
  verdict, on frames that equal those of FFmpeg, libmpeg2 and the MPEG reference decoder.
* Good, because a field picture with a part that no slice codes is refused although FFmpeg alone
  shows it.
* Bad, because the patch is one more change to FFmpeg that every update of FFmpeg has to carry.
* Bad, because some sound layouts stay outside: a field picture alone in a packet, as Matroska,
  MP4 and AVI may store it; 17 or more zero bytes of stuffing between the two field pictures; a
  first frame of an I field with a P field after a sequence end code; B frames of field
  pictures before the second I or P picture of a stream in a group marked closed; and a
  recording cut so that FFmpeg's parser pairs the second field picture of one frame with the
  first of the next until the next sequence header.
* Neutral, because the field presentation of ADR 0264 has no proof for field pictures. A stream
  with one gets the default measurement on stored pictures and is refused by that option.

### Confirmation

`tests/decode/field_pictures.rs` compares every frame of five streams with the frames
`tests/support/field_pictures.rs` computes without a decoder, in an elementary, a program and a
transport stream, and pins the refusal of 13 streams with its place and message. The
tests of `mpeg_video.rs` whose names hold "field" pin each row of the table.
`every_fixture_decodes_to_its_pinned_digest` shows that no other fixture changed.

## Pros and Cons of the Options

### Read both field pictures of a packet as one frame, and have FFmpeg follow the macroblocks of each

The parser reads a second picture in a packet when the first is a field picture and checks that
the two are the fields of one frame. FFmpeg, decoded strictly, checks that the slices of each
field picture cover it once.

* Good, because all 234 damaged copies below are refused.
* Good, because the frame stays the unit of every later proof.
* Bad, because it needs a patch to FFmpeg.

### Decode field pictures without FFmpeg's strict check

seizurecheck would ask FFmpeg not to fail a packet with a field picture and rely on its own parser.

* Good, because FFmpeg needs no patch.
* Bad, because the parser reads the start of each slice and not its macroblocks. Of 36 copies
  with a slice of a first field picture that stops early or is missing, FFmpeg without the
  strict check logged an error for none and showed other frames for all 36.

### Count the macroblocks of a field picture in FFmpeg

The patch would count the macroblocks FFmpeg decodes of each field picture and compare the
count with the size of a field, as FFmpeg does for a frame picture.

* Good, because the patch is smaller.
* Bad, because a slice that stops four macroblocks early and another that codes four macroblocks
  a second time give the count of a whole field. The fixture
  `damaged-field-picture-with-slices-that-overlap.m2v` is such a stream.

### Keep refusing field pictures

Nothing changes.

* Good, because nothing can go wrong.
* Bad, because material that decoders agree on gets no verdict, which martinfrancois counts as a
  restriction for no reason.

## More Information

Measured on 2026-11-30 with seizurecheck on this branch, the FFmpeg 9.0.2 build with the five
patches, the `ffmpeg` program 8.1.3 of Alpine 3.24, libmpeg2 0.5.1 and the decoder of the MPEG
Software Simulation Group's `mpeg2vidcodec` 1.2. "The model" is the frames the writer of a
hand-written stream computes without a decoder.

Sound streams, frame by frame:

| Streams | seizurecheck against | Result |
| --- | --- | --- |
| the 5 sound fixtures of 10 frames, also in a program and a transport stream | the model, FFmpeg 8.1.3, libmpeg2, the reference decoder | every sample equal |
| the fixture that starts with an open group | the same | seizurecheck's 7 frames equal the last 7 of each decoder. Each shows 2 B frames before them, predicted from a group the stream does not hold, and libmpeg2's differ from FFmpeg's |
| 3 streams of two sequences joined by a sequence end code, the second starting with two I field pictures, 10 to 20 frames | the model, FFmpeg 8.1.3, libmpeg2 | every sample equal |
| 4 hand-written streams 48, 80 and 112 lines high, where a field has 2 or 4 macroblock rows and the last is cropped, one of them 80 pixels wide with 4:2:2 chroma | the model | every sample equal |
| 7 streams of the reference encoder, 352 by 288, 24 frames each: I, P and B field pictures, both field orders, 4:2:0 and 4:2:2 | FFmpeg 8.1.3 | every sample equal |
| the same | libmpeg2, the reference decoder | mean difference of a frame at most 0.041 and 0.011 of 255. A stream of frame pictures of the same encoder gives 0.023 and 0.008 |
| `mpeg2/sony-ct3.bs` of FFmpeg's test suite, 720 by 480, 3 frames of field pictures between 4 frame pictures | FFmpeg 8.1.3, libmpeg2, the reference decoder | equal, at most 0.029, at most 0.009 |
| `mpeg2/t.mpg`, 352 by 288, 353 frames of field pictures | FFmpeg 8.1.3 | seizurecheck's 351 frames equal. It refuses the last frame: a sequence end code stands between its two field pictures |

For that last frame of `mpeg2/t.mpg` FFmpeg shows 353 frames, libmpeg2 352 and the reference
decoder 351. Their first 351 differ from FFmpeg's by at most 0.069 and 0.013 of 255.

Damaged streams. A hand-written stream of 9 frames of 96 by 96 pixels was damaged in one field
picture, the first or the second of an I, a P and a B frame, on each of its three macroblock
rows: 18 copies of each kind.

| Damage to a field picture | Copies | FFmpeg, strict, with the patch | seizurecheck |
| --- | --- | --- | --- |
| a slice missing | 18 | 18 refused | 18 refused by the parser |
| a slice that stops after two macroblocks, or one before its end | 36 | 36 refused | 36 refused by FFmpeg |
| a slice written twice, also in place of a missing one | 36 | 36 refused | 36 refused by the parser |
| a second slice that codes macroblocks again, also with another slice cut by as many | 36 | 36 refused | 36 refused by FFmpeg |
| the field picture overwritten with zeros, or its slices | 36 | 36 refused | 36 refused by the parser |
| the field picture missing | 18 | 18 refused | 18 refused by the parser |
| a frame picture in its place | 18 | 18 refused | 18 refused by the parser |
| the parity of the other field picture | 18 | none refused, other frames | 18 refused by the parser |
| another temporal reference | 18 | none refused, same frames | 18 refused by the parser |

A stream whose first frame has a P field with one macroblock that predicts from its own field
is refused by FFmpeg with the patch, and so is a stream with that macroblock in the I frame of a
later group, where it reads the frame before. Without the patch FFmpeg decodes the second
stream to the frames libmpeg2 and the reference decoder show. It is refused all the same: with
zero bytes in place of the frames before that group, every decoder would show the frame
predicted from an older one.

No sound stream that was measured has such a macroblock. A count in FFmpeg's decoder found
10,869 macroblocks that are not intra in the P fields of I frames: in `mpeg2/sony-ct3.bs`,
`mpeg2/t.mpg` and `mpeg2/mpeg2_field_encoding.ts` of FFmpeg's test suite, in the 7 streams of
the reference encoder and in 2 of the fixtures. Every one reads the I field of its frame, with
field or 16 by 8 prediction.

`main` refuses every stream above that holds a field picture at its first field picture. Every
fixture that `main` has decodes to the digest it pins, with the new build. Of the 23 files with
MPEG-2 video in FFmpeg's test suite, 20 give the same result as a build of `main` at 155acd3:
the same message, or for the 8 with a verdict the same JSON report byte for byte. The other 3
are the files with field pictures that `main` refuses for them, and
[the page of those samples](../research/mpeg-samples-of-ffmpegs-test-suite.md) has what each
gets now.

Related records: [ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md)
for the zero bytes after a frame, [ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md)
for a recording that stops inside its last frame, and
[ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) for the field
presentation. Look at this record again when FFmpeg's own decoder learns to count the
macroblocks of field pictures: the patch can then go.
