---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Animated PNG delays reach the analysis at their stored fraction

Narrowed by [ADR 0224](0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md):
a delay of 0 lasts 1/10 s instead of FFmpeg's 1/15 s, and a delay under 11 ms is analysed for the
100 ms browsers show.

## Context and Problem Statement

An animated PNG states each frame's delay as a fraction of a second, a numerator and a
denominator of 16 bits each. FFmpeg's APNG reader turns every delay into ticks of 1/100,000 s and
rounds it to the nearest tick, so a delay of 1/30 s becomes 3,333 ticks and frame 300 starts at
9.999 s instead of 10 s. The decoder handed these times to the analysis as exact. A flash 0.1 ms
inside a one-second window it should have left changed a verdict under ITU-R BT.1702-3
([ADR 0109](0109-command-tests-write-animated-png-inputs.md),
[issue 36, animated PNG frame delays reach the analysis rounded to 1/100,000
s](https://github.com/martinfrancois/seizurecheck/issues/36)).

How does the decoder give the frames of an animated PNG the times the file states?

## Decision Drivers

* A frame time is exact integer arithmetic that gives the same result on every platform
  ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)).
* FFmpeg decides which frames the file holds, and the decoder reads the same frames.
* A file whose delays FFmpeg reads exactly keeps the times it has now, and so do the pinned
  digests of its fixtures.
* What the decoder cannot read exactly, a report names as an interpretation
  ([ADR 0111](0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md)).

## Considered Options

* Read the delays from the file, check them against FFmpeg's times and use the exact ones
* Take the delay from each packet FFmpeg hands over
* Keep FFmpeg's times and name the rounding as an interpretation

## Decision Outcome

Chosen option: "Read the delays from the file, check them against FFmpeg's times and use the
exact ones", because it gives every frame its stated time in a time base fixed before the first
frame, and the check ties each delay to the frame FFmpeg decodes.

`crates/seizurecheck-decode/src/apng.rs` reads the delay of every `fcTL` chunk of an APNG file in file
order and skips every other chunk unread. It takes each delay as FFmpeg's APNG reader does: a
denominator of 0 means 100, and a numerator of 0 means one frame at 15 frames per second, FFmpeg's
`default_fps`.

* When every delay is a whole number of FFmpeg's ticks, nothing changes: the frames keep FFmpeg's
  times in 1/100,000 s.
* Otherwise the frames get a time base of one tick per second divided by the least common
  multiple of the delays' denominators in lowest terms, and every frame starts at the sum of the
  delays before it. Delays of 1/30 s give a time base of 1/30 s, and frame 300 starts at tick
  300, exactly 10 s. The clock gets no stated frame rate then, so no frame grid
  ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)) moves a time.
* Before a frame gets its exact time, the decoder checks that FFmpeg's time and duration for that
  frame are the sum and the delay it computes with FFmpeg's rounding, to the nearest tick and
  halves away from zero. A frame that fails the check ends the decoding with
  `TimestampProblem::DelayNotAsRead`: the file and FFmpeg disagree on which frame is which.
* When the least common multiple does not fit 32 bits, the frames keep FFmpeg's rounded times.
  `Notes::rounded_frame_delays` counts the frames whose delay FFmpeg rounded, and every rule set
  lists the interpretation `frame-delays-rounded`.

Each rule set's analysis version goes up by one, because an APNG file with such delays can get
another verdict ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because an APNG file at 30 frames per second is analysed at exactly 30 frames per second.
* Good, because every existing fixture keeps its digest: their delays are tenths of a second.
* Good, because a loop repeats the pass at its exact length, so the passes do not drift either.
* Good, because the command tests write each delay as `1 / frames_per_second` s again. The grid of
  1/50,000 s that [ADR 0109](0109-command-tests-write-animated-png-inputs.md) gave them to work
  around the rounding is gone.
* Bad, because the decoder reads the file a second time, chunk header by chunk header, when it
  opens an APNG file.
* Bad, because the rule repeats FFmpeg's reading of a zero delay and its rounding. A later FFmpeg
  that reads them otherwise fails the check, and the fixture test shows it.

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/apng.rs` hold the edges: delays FFmpeg holds,
1/30 s, mixed denominators with FFmpeg's rounded times, a zero numerator and denominator, and the
32-bit limit on both sides. `animated_png_delays_keep_the_fraction_the_file_states` and
`animated_png_delays_stay_exact_in_a_loop` in `crates/seizurecheck-decode/tests/decode/images.rs`
decode `apng-delays-of-a-thirtieth.apng`, 31 frames of 1/30 s that `tests/fixtures/generate.sh`
writes. `animated_png_delays_stay_exact_in_a_file_without_its_end` decodes the 31 frames of a
copy without its `IEND` chunk, `damaged-apng-without-its-end.apng`, which ADR 0304 then refuses
as cut, and
`animated_png_delays_ffmpeg_reads_exactly_keep_its_times` checks that a file with delays of
1/10 s keeps FFmpeg's times. `a_frame_takes_its_exact_time_only_at_the_time_ffmpeg_read_for_it`
checks `DelayNotAsRead` and its message. `each_note_of_the_decoder_is_an_interpretation` in
`crates/seizurecheck-cli/src/decoder.rs` and
`animated_png_delays_no_time_base_holds_are_listed_as_rounded` in
`crates/seizurecheck-cli/tests/reports.rs` check the interpretation.

## Pros and Cons of the Options

### Read the delays from the file, check them against FFmpeg's times and use the exact ones

The decoder reads the `fcTL` chunks itself when it opens the file and checks each frame against
FFmpeg's time for it.

* Good, because the time base is known before the first frame is yielded.
* Good, because the check catches a file in which the two readings count different frames.
* Bad, because a second reader of the file has to agree with FFmpeg's on what a delay of 0 means.

### Take the delay from each packet FFmpeg hands over

Each packet of FFmpeg's APNG reader starts with the frame's `fcTL` chunk, so the delay is in the
packet.

* Good, because only FFmpeg reads the file.
* Bad, because a delay is known only when its frame is read, and the time base of the frames
  must be fixed before the first one.

### Keep FFmpeg's times and name the rounding as an interpretation

The decoder would keep the times and say in every report that the delays were rounded.

* Good, because nothing in the decoder changes.
* Bad, because a file at 30 frames per second would still be analysed at about 30.003 frames per
  second, and a count at the edge of one second can change its verdict.

## More Information

FFmpeg's APNG reader is `libavformat/apngdec.c`, read on its `release/8.0` branch and at tag
`n9.0.2`, the version seizurecheck links. Both set the time base of 1/100,000 s, take a denominator of
0 as 100 and a numerator of 0 as 1/`default_fps`, 15 by default, and round each delay with
`av_rescale_q`. Both end the frames at `IEND` or at the end of the file, and both stop with an
error at an `fcTL` chunk whose length is not 26. The fixture tests run the FFmpeg that seizurecheck
links, so the check above confirms the rule for that version. In APNG files written with
Python's `zlib` and read with the Alpine 3.24.4 package `ffmpeg` 8.1.3, delays of 1/30, 1/25,
7/1000 and 1/3 s came out as 3,333, 4,000, 700 and 33,333 ticks, at 0, 3,333, 7,333 and 8,033,
and delays of 0/30, 1/0 and 3/7 s as 6,667, 1,000 and 42,857 ticks. The unit tests hold these
numbers.

Look at this again when FFmpeg's pinned version changes.
