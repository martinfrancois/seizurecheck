---
status: accepted
date: 2026-12-25
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pictures of a VVC stream that FFmpeg does not return are counted

## Context and Problem Statement

FFmpeg's VVC decoder leaves out pictures without a message in these cases
([issue 979](https://github.com/martinfrancois/seizurecheck/issues/979)):

* A picture that starts a coded video sequence can say that the pictures that still wait are not to be shown
  (`sh_no_output_of_prior_pics_flag`, ITU-T H.266 7.4.8).
* The pictures that can be predicted from before a clean random access picture (RASL pictures) are not shown where
  that picture starts a sequence: at the start of the stream and after the end of a sequence.
* Where a sequence starts at a gradual decoding refresh picture, no picture before its recovery point is shown.
* A picture can be marked as not to be shown (`ph_pic_output_flag`, ITU-T H.266 7.4.3.8).

A decoder has to leave them out, but a player can still show some of them, and a flash in them is not checked. The
check of the order of the pictures
([ADR 0620](0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md)) does not see them:
the pictures that do come back are in order. For HEVC the report says how many pictures are missing
([ADR 0484](0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md)).

What does seizurecheck say about them in a VVC stream?

## Decision Drivers

* A pass must not hide pictures that were never analysed.
* A crafted file must not reach much code of our own.
* A recording that starts inside a stream keeps its verdict, as for H.264 and HEVC.

## Considered Options

* Follow each packet to its frame, and count each picture that does not come back
* Read which pictures the stream marks as not to be shown, and count the others
* Refuse a VVC stream of which a picture does not come back

## Decision Outcome

Chosen option: "Follow each packet to its frame, and count each picture that does not come back", because FFmpeg
itself then shows which pictures are missing, and seizurecheck reads no more of the stream than the types of its
units, as for ADR 0620.

The report has the pictures in the two places it has them for HEVC:

* The start that was left out: the RASL pictures of the random access picture that starts the stream, and the
  pictures before the recovery point where the stream starts at a gradual decoding refresh picture. That picture is
  one of them, unless it is the recovery point itself. seizurecheck does not read where the recovery point is. FFmpeg
  leaves no picture out from it on in the order they are decoded, so the pictures that do not come back and were
  decoded before the earliest one that does are those before it.
* The dropped pictures: every other picture that does not come back. Those before the recovery point of a refresh that
  starts a later sequence count at that start, once its first frame comes back. Any other counts at the next start of
  a sequence or at the end of the stream.

Where a sequence starts before the recovery point of the one before it was reached, FFmpeg goes on to leave pictures
out, and seizurecheck goes on to count them, at the first frame that comes back. A random access picture inside a
sequence makes FFmpeg return pictures before the recovery point, but it holds on to that point and leaves pictures out
again from the next start of a sequence on. seizurecheck counts those at that start too.

A picture that the stream marks as not to be shown counts too. The report says so for every VVC stream with dropped
pictures. None of the 17 conformance streams of JVET tried here has such a picture or allows one
(`pps_output_flag_present_flag`).

### Consequences

* Good, because no picture of a VVC stream is left out without a word.
* Good, because the count holds for any reason FFmpeg has to leave a picture out.
* Bad, because a stream with pictures that are not to be shown gets a note on dropped pictures, though nothing is
  wrong with it. The number and the time of the note say little there.
* Bad, because where FFmpeg drops the picture at the recovery point itself, the pictures decoded between it and the
  first one that comes back count as the start that was left out.
* Bad, because pictures that are shown after the first frame behind a recovery point and decoded before it count until
  they come back. Where `--to` ends the analysis between the two, the number is too high.
* Bad, because after a random access picture inside a sequence before the recovery point, pictures at later starts of a
  sequence can count for a moment too. The JSON report can then name a last place that is too late.
* Neutral, because the verdicts and the analysis versions stay
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

`crates/seizurecheck-decode/src/vvc.rs` tests the counting. `crates/seizurecheck-decode/tests/decode/vvc_left_out.rs`
decodes a stream that comes twice and says at the join to leave out the pictures that wait, one with a clean random
access picture after the end of a sequence, and two that start at a random access picture. Of the 5 pictures that wait
at the join, FFmpeg keeps the one with the same order count as the new picture. The file also holds that streams whose
pictures all come back get no note. The tests of the report and of the command line hold the words.

## Pros and Cons of the Options

### Follow each packet to its frame, and count each picture that does not come back

The number that goes with each packet (ADR 0484) shows which picture did not come back.

* Good, because the code for HEVC does most of it.
* Bad, because it cannot tell a picture that is not to be shown from one that is.

### Read which pictures the stream marks as not to be shown, and count the others

seizurecheck would read `ph_pic_output_flag` of each picture.

* Good, because the count would hold only pictures the stream says are shown.
* Bad, because the flag stands behind most fields of the picture header, whose lengths the parameter sets give. That
  takes a parser for three kinds of header, which ADR 0620 decided against.

### Refuse a VVC stream of which a picture does not come back

Such a file would get no verdict.

* Good, because no part of a file with a verdict is left out.
* Bad, because the file is legal, and for H.264 and HEVC a recording of the same kind gets a verdict.

## More Information

FFmpeg 9.0.3 decides which pictures it returns in `ff_vvc_set_new_ref` and `ff_vvc_output_frame` in
`libavcodec/vvc/refs.c`, and where a sequence starts in `decode_recovery_flag` in `libavcodec/vvc/ps.c`.
