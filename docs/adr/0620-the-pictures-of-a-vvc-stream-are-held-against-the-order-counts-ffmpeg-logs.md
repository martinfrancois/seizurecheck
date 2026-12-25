---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pictures of a VVC stream are held against the order counts FFmpeg logs

## Context and Problem Statement

A VVC stream states how many pictures can come before one that is shown earlier (`dpb_max_num_reorder_pics`,
ITU-T H.266 7.4.5). FFmpeg returns the pictures by this number (`ff_vvc_output_frame` in
`libavcodec/vvc/refs.c`). Where a stream states too few, a picture comes back after one that is shown later, and
FFmpeg says nothing. One bit changed in a stream of 24 pictures shows it
([issue 945](https://github.com/martinfrancois/seizurecheck/issues/945)). In a transport stream that states a time
for its first picture alone, seizurecheck analysed the pictures mixed up and gave a verdict.

An HEVC stream of that kind gets no verdict
([ADR 0616](0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md)). There
seizurecheck reads the picture order count of each picture itself. FFmpeg's parser for VVC does not hand the
count on.

How does seizurecheck find out that the pictures of a VVC stream come back out of order?

## Decision Drivers

* The pictures are analysed in the order they are shown in, or there is no verdict.
* A stream that states its numbers rightly keeps its verdict.
* A crafted file must not reach much code of our own.

## Considered Options

* Take the order count from FFmpeg's log
* Read the picture headers
* Refuse a VVC stream in which a picture has no time of its own

## Decision Outcome

Chosen option: "Take the order count from FFmpeg's log", because it is the count FFmpeg itself used, and
seizurecheck reads no header for it.

FFmpeg's VVC decoder logs a line with the picture order count of each picture it returns, at the debug level.
seizurecheck already reads two lines of FFmpeg's log at that level
([ADR 0610](0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md)). FFmpeg returns the
picture in the same call, because seizurecheck asks for low delay
([ADR 0200](0200-the-decoder-runs-on-one-thread.md)).

The counts start again with each coded video sequence. One starts at an IDR picture, and at a clean random access
or gradual decoding refresh picture behind the end of a sequence. The type of a unit is in the two bytes of
its header, and that is all seizurecheck reads of the stream. It passes over the units that FFmpeg passes over: those
with a header FFmpeg refuses, and those of a reserved type.

FFmpeg goes by the end of a sequence only where it is in the packet of the next picture (`decode_nal_units` in
`libavcodec/vvc/dec.c`). An encoder writes it behind the last picture, and so FFmpeg's parser puts it into the packet
before. At a random access picture that follows, other than an IDR picture, FFmpeg then goes on with the old sequence.
It returns the pictures that are shown before that picture and predicted from the sequence before, which a decoder has
to leave out. A stream of that kind gets no verdict.

The rule for the counts is the one of ADR 0616: the decoding ends at a
frame that has a lower count in the same sequence, or the same count, or belongs to a sequence before.

A frame without such a line ends the decoding too. So a later FFmpeg that words the line in another way cannot
switch the check off unnoticed: every VVC file would then get no verdict, and the tests fail.

### Consequences

* Good, because no verdict rests on pictures in the wrong order.
* Good, because the check looks at the frames themselves, so it does not depend on the reason for a wrong order.
* Bad, because a stream gets no verdict that a player shows in the right order when it goes by the times of a
  container.
* Bad, because the check hangs on the text of a line in FFmpeg's log.
* Bad, because a stream that follows the standard gets no verdict where a sequence ends in the packet before a clean
  random access or gradual decoding refresh picture. We know of no such file from a real program.
* Bad, because a stream that joins two recordings at a clean random access picture without the end of a sequence
  gets no verdict where the count falls there. Such a stream breaks the standard.
* Neutral, because the check does not see pictures that FFmpeg leaves out where a stream asks for it. They are counted
  ([ADR 0625](0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md)).
* Neutral, because the analysis versions stay: a file only loses a verdict
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

`crates/seizurecheck-decode/tests/decode/vvc_order.rs` decodes a stream with one bit changed in its headers, in a
transport stream with one time and in MP4. Each gives an error, and so does a stream with the end of a sequence in
the packet before a clean random access picture. The stream with the right headers gives all its
frames, also when it comes twice in a row. `crates/seizurecheck-decode/src/vvc.rs` tests where a sequence starts and
the line of the log.

## Pros and Cons of the Options

### Take the order count from FFmpeg's log

FFmpeg logs the order count of each picture it returns, and seizurecheck holds it against the packet.

* Good, because the whole check is a few lines on top of the one for HEVC.
* Bad, because the text of the line is no promise of FFmpeg. The version is pinned, and a test notices a change.

### Read the picture headers

seizurecheck reads the count of each picture from the stream itself.

* Good, because it does not depend on FFmpeg's log.
* Bad, because the count comes behind fields whose length the parameter sets give, so seizurecheck would need a
  parser for three kinds of header.

### Refuse a VVC stream in which a picture has no time of its own

Only a stream that gives each picture a time would get a verdict.

* Good, because the check on the times of the frames then finds every wrong order.
* Bad, because a transport stream with right headers that leaves times out would lose its verdict.
