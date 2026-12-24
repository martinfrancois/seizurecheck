---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pictures FFmpeg drops where an HEVC sequence starts are counted

## Context and Problem Statement

An HEVC stream can go on with a new coded video sequence in the middle of a file, as where a file joins
two recordings. FFmpeg's decoder then drops two kinds of pictures and logs no message:

* The leading pictures of a broken link access picture, or of a clean random access picture after a
  unit that ends a sequence, that can predict from pictures before it (RASL pictures). A decoder does
  not output them (ITU-T H.265 8.1.3).
* Decoded pictures that still wait to be shown, where the picture that starts the sequence says not to
  output them. `no_output_of_prior_pics_flag` says it, and a clean random access picture after the end
  of a sequence counts as if it did (ITU-T H.265 C.5.2.2).

[ADR 0443](0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md)
counts such pictures only at the start of a file. Later ones were gone without a word: of a test stream
of 24 frames, 21 or 19 were analysed and got a verdict. In a container with times the note on empty
slots of the frame rate covers them, and in a bare stream nothing did
([issue 867](https://github.com/martinfrancois/seizurecheck/issues/867)).

What does the report say about them, and how does seizurecheck know how many there are?

## Decision Drivers

* A pass must not hide pictures that were never analysed.
* A count must be right, or the report must say that it is not known.
* A whole stream gets no note.

## Considered Options

* Follow each packet to its frame
* Count the leading pictures alone and say that others may be missing
* Compute from the headers which pictures the decoder discards
* Refuse the file

## Decision Outcome

Chosen option: "Follow each packet to its frame", because FFmpeg itself then shows which pictures it
dropped, of both kinds. seizurecheck reads which pictures start a sequence and which leading pictures FFmpeg
skips there, and models nothing of the order in which FFmpeg returns the others.

* Each HEVC packet gets a number, which FFmpeg copies to the frame it decodes from the packet
  (`AV_CODEC_FLAG_COPY_OPAQUE`). seizurecheck keeps the number of each picture whose header says that
  it is shown (`pic_output_flag`) until its frame comes back. A picture that says it is not shown never
  counts.
* A clean random access picture starts a sequence where FFmpeg takes it for one: a unit that ends a
  sequence counts for its packet where it comes first in it, and for the next packet alone otherwise.
* FFmpeg returns or discards every picture before the start of a sequence before the first frame after
  it. When that frame comes back, the pictures before the start that are still missing were dropped.
  The skipped leading pictures of the start are added, which seizurecheck reads from their unit type.
  A frame that came back later all the same would end the decoding
  ([ADR 0616](0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md)).
* A picture that the edit list of an MP4 or MOV file leaves out does not count, as the file does not
  show it. An edit starts with the last picture at or before its start, by the times of the pictures.
  The duration of a packet is not used, as at a variable frame rate it can be the step of the decoding
  time.
* A picture that is missing at the end of the stream counts too, whatever the reason. FFmpeg also
  withholds pictures after the end of a sequence that no random access picture follows, against the rules
  of HEVC. They count at the next start of a sequence or at the end, not where they were.
* What comes before the first random access picture and its own leading pictures stay with ADR 0443.

The report names how many pictures were dropped, at how many places, and the time of the first frame
after the first and after the last of them. With `--from` the count still starts at the start of the
video, and the summary and the HTML report say so. The summary says it under its first line, labelled "Left
out" as the start of a recording is, the HTML report under its counts, and the JSON report in
`video.dropped_pictures`. Each verdict lists the interpretation `pictures-dropped-at-a-sequence-start`.
The verdicts do not change, nor do the analysis versions.

### Consequences

* Good, because no HEVC picture that says it is shown is dropped without a word, in a bare stream and
  in a container alike.
* Good, because the count is right for any reason FFmpeg has to drop a picture.
* Bad, because a file whose encoder sets `no_output_of_prior_pics_flag` gets the note though no
  conforming decoder shows those pictures. A player can still show them.
* Neutral, because the times after a join in a bare stream follow one another without a gap, as the
  frames FFmpeg returns are timed by the frame rate.
* Neutral, because a file joined by copying packets, as FFmpeg's `concat` does, has no such unit at the
  join. Its leading pictures name references the file does not hold, FFmpeg logs that, and the file gets
  no verdict, before this change as after it.

### Confirmation

`crates/seizurecheck-decode/src/sequence_starts.rs` tests the counting.
`crates/seizurecheck-decode/tests/decode/sequence_starts.rs` decodes
`hevc-joined-at-a-broken-link.hevc`, the same in a transport stream, and
`hevc-joined-after-an-end-of-sequence.hevc`, on one thread and on four, and two in MP4 whose edit lists
show a part of the dropped pictures and none. It
fails when any other fixture gets the note. `crates/seizurecheck-cli/tests/reports.rs` checks the summary, the JSON field and
the interpretation, and the tests of the report crate the words of the HTML report.

## Pros and Cons of the Options

### Follow each packet to its frame

A number goes with each packet through the decoder and comes back with its frame.

* Good, because it needs one field more of the slice header than seizurecheck read before, the flag
  that says whether a picture is shown, which it passed over.
* Bad, because it rests on FFmpeg copying the number. FFmpeg documents that, and a frame without it
  would make every picture count as dropped, which the tests on whole streams show.

### Count the leading pictures alone and say that others may be missing

seizurecheck would count the pictures whose unit type says that they can predict from before the start,
and the report would say that others may be missing.

* Good, because the unit types alone give the count.
* Bad, because the count is too low where pictures waited, and the note would stay vague where the
  number is known.

### Compute from the headers which pictures the decoder discards

seizurecheck would follow the output process of ITU-T H.265 C.5.2.

* Good, because it needs nothing from FFmpeg.
* Bad, because it needs more of the parameter sets, and a difference from FFmpeg gives a wrong count.

### Refuse the file

A file in which FFmpeg drops a picture at such a place would get no verdict.

* Good, because no part of a file with a verdict is left out.
* Bad, because the file is legal, its other frames can be analysed, and the start of a recording is
  treated the other way.

## More Information

FFmpeg 9.0.3 skips the leading pictures in `decode_slice` of `libavcodec/hevc/hevcdec.c` and discards
the waiting ones in `ff_hevc_output_frames` of `libavcodec/hevc/refs.c`.
