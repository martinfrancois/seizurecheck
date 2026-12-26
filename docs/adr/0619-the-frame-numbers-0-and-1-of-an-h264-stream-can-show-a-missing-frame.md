---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The frame numbers 0 and 1 of an H.264 stream can show a missing frame

## Context and Problem Statement

seizurecheck finds a missing frame of an H.264 stream by its frame numbers
([ADR 0085](0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md)). This record narrows it and
[ADR 0265](0265-h264-counts-follow-the-active-sequence.md). The rule never reported the numbers 0 and 1, because a
picture can mark every earlier picture as unused, after which the pictures count on from 0 (ITU-T H.264, 7.4.3), and the
reader could not see that mark. It also counted on from the number such a picture states itself. So two losses went
unnoticed ([issue 942](https://github.com/martinfrancois/seizurecheck/issues/942)):

* A frame right before the number 0 or 1, wherever the numbers wrap around. In a stream with numbers of 4 bits that is
  every 16 frames. Before the number 1 this holds only for a stream that states its order counts, as ADR 0610 refuses
  a skipped 0 in the others.
* Frames after a picture with the mark. Where the picture has the number 5 and the next five frames are lost, the
  number 6 of the next one looked like the one after 5.

FFmpeg decodes on after both with copies of earlier frames, and the verdict is on another video. Since
[ADR 0610](0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md) the reader finds the mark. When do
the numbers show a loss?

## Decision Drivers

* A frame that others depend on must not go missing without an error.
* An undamaged file must not be refused.

## Considered Options

* Report every number that does not follow, and count on from 0 after the mark
* Count on from 0 after the mark, and still never report 0 and 1
* Report 0 and 1 only where the number before is one of the last two before the numbers wrap around

## Decision Outcome

Chosen option: "Report every number that does not follow, and count on from 0 after the mark", because it is what the
standard says, and only an IDR picture and the mark can start the numbers again.

The picture with the mark is itself held against the number before it. All its slices state that number. The pictures
after it are held against 0. A header that seizurecheck cannot read up to the mark gives the stream no verdict, as ADR
0610 says.

A slice of a redundant coded picture repeats a part of the picture before it and states its number. It is passed over,
as FFmpeg does. Where it states another number, the picture it repeats is missing, and that is a gap too. Numbers of
different lengths are not compared, as ADR 0265 says.

A second field that keeps the number of a first field with the mark is a gap by this rule too. The error still names
the field that is left alone, which says more.

### Consequences

* Good, because both losses are found.
* Bad, because a stream that goes back to 0 or 1 without an IDR picture or the mark gets no verdict. That breaks the
  standard, and the numbers cannot tell it from a loss. A stream joined at such a place was refused before at all
  other numbers.
* Bad, because a loss stays unnoticed where the lost frame itself starts the count again and the last number before it
  was 0 or 1. The next picture then has the number 1 as well.
* Neutral, because the analysis versions stay: a file only loses a verdict
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

The unit tests of `crates/seizurecheck-decode/src/h264.rs` hold the numbers after a picture with the mark in streams
of three kinds of order counts, for pictures that others depend on and pictures that none does, and lower numbers
without the mark, and the slices of a redundant picture with and without that picture.
`a_frame_missing_where_the_h264_frame_numbers_start_again_is_damage` in
`crates/seizurecheck-decode/tests/decode/refusals.rs` decodes two x264 streams that lack the frame before the number 0
and before the number 1. The other H.264 fixtures, whole streams with numbers that wrap around among them, decode as
before.

## Pros and Cons of the Options

### Report every number that does not follow, and count on from 0 after the mark

The rule of ADR 0085 holds for all numbers.

* Good, because it has no exception.
* Bad, because it relies on reading the mark, which stands far into the slice header.

### Count on from 0 after the mark, and still never report 0 and 1

Only the second loss would be found.

* Good, because a stream that breaks the standard and starts again without the mark keeps its verdict.
* Bad, because a frame lost where the numbers wrap around goes unnoticed.

### Report 0 and 1 only where the number before is one of the last two before the numbers wrap around

The rule would find a single frame lost there, and pass over any other step to 0 or 1.

* Good, because it finds the most likely loss.
* Bad, because two frames lost at the same place go unnoticed.
