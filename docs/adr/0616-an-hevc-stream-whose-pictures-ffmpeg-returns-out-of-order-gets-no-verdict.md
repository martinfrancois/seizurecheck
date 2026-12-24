---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An HEVC stream whose pictures FFmpeg returns out of order gets no verdict

## Context and Problem Statement

The pictures of an HEVC stream can come in another order than they are shown in. The stream states how many can
come before one that is shown earlier (`sps_max_num_reorder_pics`), and how many a decoder has to keep
(`sps_max_dec_pic_buffering_minus1`, both ITU-T H.265 7.4.3.2.1). Once more than that wait or are kept, FFmpeg
returns the waiting picture that is shown first (`ff_hevc_output_frames` in `libavcodec/hevc/refs.c`), as the
standard has it (C.5.2.2). Where a stream states too few, a picture comes back after one that is shown later.
FFmpeg returns every picture and says nothing.

A second cause is a unit that ends a coded video sequence behind another unit of the packet of a clean random
access picture. FFmpeg takes it for the end of a later sequence
([ADR 0484](0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md)). It then returns that
picture before the pictures that are shown before it and follow it in the stream.

In a bare stream the frames get their times in the order in which they come back. seizurecheck then analysed
the video with its pictures mixed up, and a flash could have another length and count
([issue 932](https://github.com/martinfrancois/seizurecheck/issues/932)). In MP4 and in a transport stream each
picture has a time of its own. The times then go back, and such a file already got no verdict, with a message
about its times.

What does seizurecheck do with such a stream?

## Decision Drivers

* The pictures are analysed in the order they are shown in, or there is no verdict.
* A stream that states its numbers rightly keeps its verdict.

## Considered Options

* Give no verdict
* Put the frames back in order
* Hold the stated numbers against the stream

## Decision Outcome

Chosen option: "Give no verdict", because players do not agree on the order they show such a stream in, and
where its headers state too few pictures, the stream breaks the standard.

seizurecheck already reads the picture order count of each picture and gives each packet a number that FFmpeg
hands on to the frame ([ADR 0484](0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md)). It
holds each frame against the one before. The decoding ends at a frame that has a lower count in the same coded
video sequence, or the same count, or belongs to a sequence before. It also ends at a frame whose count
seizurecheck cannot read, or for which it awaits no picture. FFmpeg reports an error for each such stream that we
know of, so that is only a safeguard.

The refusal says that seizurecheck does not read the stream, as for H.264
([ADR 0610](0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md)).

### Consequences

* Good, because no verdict rests on pictures in the wrong order.
* Good, because the check looks at the frames themselves, so it does not depend on the reason for a wrong order.
* Good, because a file in a container now gets a message that names the reason.
* Bad, because a stream gets no verdict that a player shows in the right order when it goes by the times of a
  container.
* Bad, because a file that joins two recordings at a clean random access picture without a unit that ends the
  sequence gets no verdict where the count falls there, also when FFmpeg returns the frames in the order of the
  file. Such a stream breaks the standard. Where leading pictures follow the join, they can be predicted from
  pictures of the other recording.
* Bad, because such a join goes unnoticed where a picture of the first recording comes back after it with a
  higher count than the picture at the join. FFmpeg reports an error where the second recording has a picture
  with the same count. No such file is known.
* Neutral, because FFmpeg returns the pictures of a VVC stream by the same rule. They are checked in another way
  ([ADR 0620](0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md)).
* Neutral, because the analysis versions stay: a file only loses a verdict
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

`crates/seizurecheck-decode/tests/decode/hevc_order.rs` decodes a stream with one bit changed in its headers, so
that they state one picture too few out of order, bare, in a transport stream and in MP4, and a bare one that
states one too few to keep. It also decodes a bare stream with an end of a sequence that FFmpeg overlooks. Each
gives an error. The stream with the right headers gives all its frames.
`crates/seizurecheck-decode/src/return_order.rs` tests the rule within a sequence, at the start of a new one and
for a picture whose count cannot be read. The tests of `crates/seizurecheck-decode/src/hevc.rs` hold it against
slice headers: a count that wraps, one below 0, a picture that is not shown and a join without an end.

## Pros and Cons of the Options

### Give no verdict

The decoding ends at the first frame that comes back too late.

* Good, because nobody has to guess what a player shows.
* Bad, because a wrong header takes the verdict away.

### Put the frames back in order

seizurecheck would hold up to 16 frames back and sort them by their counts.

* Good, because the stream gets a verdict on the order the standard gives it.
* Bad, because a player that uses FFmpeg shows the wrong order, and a flash that only it shows would be missed.
* Bad, because every HEVC video would need the memory for the frames held back, or a second reading.

### Hold the stated numbers against the stream

The headers alone say how many pictures come before one that is shown earlier.

* Good, because the stream is refused before a frame comes back.
* Bad, because the pictures to keep also depend on which ones later pictures refer to, and seizurecheck does not
  read those lists.
