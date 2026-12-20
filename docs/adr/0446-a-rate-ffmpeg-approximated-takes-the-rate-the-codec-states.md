---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 587, test 100, 120,000/1,001 and 120 frames per second from file to verdict](https://github.com/martinfrancois/seizurecheck/issues/587)"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A rate FFmpeg approximated takes the rate the codec states

## Context and Problem Statement

[Issue 587](https://github.com/martinfrancois/seizurecheck/issues/587) asked for files at 100,
120,000/1,001 and 120 frames per second to be tested from the file to the verdict. The decoder
fixtures for it hold the same pictures in H.264 and HEVC in MP4 and Matroska, in ProRes in MOV, and
in H.264 in MXF. Two of them stated a rate that is not the file's:

* H.264 and HEVC at 120,000/1,001 in Matroska stated 29,011/242. FFmpeg's Matroska writer stores
  the default duration of a frame in whole nanoseconds, 8,341,666 for this rate, cut off
  (`mkv_write_default_duration` in `libavformat/matroskaenc.c`). FFmpeg's reader states one second
  over that duration as a fraction with no term above 30,000 (`mkv_parse_video` in
  `libavformat/matroskadec.c`, FFmpeg 9.0.3), and 29,011/242 is the closest such fraction. The
  same happens at 60,000/1,001, which comes back as 19,001/317 from a duration cut off and as
  21,998/367 from one rounded up. At 30,000/1,001 and below the fraction is exact.
* H.264 at 120,000/1,001 in MXF stated 120. FFmpeg's MXF reader makes the edit rate the stream's
  time base, 1,001/120,000 s, and sets no average rate for H.264. `avformat_find_stream_info`
  guesses one from the frames and moves the guess to a rate of its list of common rates within 1%
  (`get_std_framerate` in `libavformat/demux.c`). That list has 24,000/1,001, 30,000/1,001 and
  60,000/1,001, and 120 but not 120,000/1,001.

The stated rate is the grid of the clock when the container rounds the times
([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)). Matroska stores
times in milliseconds, so each frame of the 120,000/1,001 file sat on a grid of 242/29,011 s. Each
step of that grid is about 3.2 ns short of a frame, which adds up to 1.4 ms after an hour. The
report also named the wrong rate. In both cases the codec's own header states the true rate, and
so does the MXF edit rate. Which rate does the decoder take?

## Decision Drivers

* The rate comes from something in the file, not from a number seizurecheck makes up.
* The decoder takes the rate FFmpeg gives wherever that rate is the file's, so a file whose
  container and codec disagree for another reason keeps the rate it had.
* Frame times stay exact at the rates broadcasters and cameras use above 60 frames per second.

## Considered Options

* Take the codec's rate where FFmpeg's approximation of it explains the rate FFmpeg states
* Take the codec's rate whenever it differs from the rate FFmpeg states
* Read the Matroska default duration and the MXF edit rate with a parser of seizurecheck's own
* Keep FFmpeg's rate and document it as a limit

## Decision Outcome

Chosen option: "Take the codec's rate where FFmpeg's approximation of it explains the rate FFmpeg
states", because it fixes both containers with one function of `stream_facts` in
`crates/seizurecheck-decode/src/ffi/mod.rs` and changes nothing for a file whose rates disagree for
another reason.

`approximated_codec_rate` returns the codec's rate in two cases:

* In Matroska, when one of the two nanosecond durations of one frame at the codec's rate, cut off
  or rounded up, reduces to the stated rate under FFmpeg's own `av_reduce` with the reader's limit
  of 30,000.
* In MXF, when the codec's rate is the edit rate and the stated rate is not twice the edit rate.
  Twice the edit rate is what FFmpeg states for a track that stores one field per edit unit, and
  that rate stays.

The decoder then takes the codec's rate both as the stated rate and as the grid of the frame slots.
A codec that states no rate, such as ProRes or FFV1, leaves FFmpeg's rate as it is, so ProRes in
Matroska at 120,000/1,001 still states 29,011/242.

### Analysis versions

The change can move the time of a frame of H.264 or HEVC at 60,000/1,001 or 120,000/1,001 in
Matroska by nanoseconds per frame, and can so in principle move a frame into or out of a window.
The analysis versions of 0.4.0 are already one above `main` for every rule set, so they stay. None
of the recorded real footage is H.264 or HEVC in Matroska above 30 frames per second, so no
recorded result moves.

### Consequences

* Good, because H.264 and HEVC in Matroska at 59.94 and 119.88 frames per second, and H.264 in MXF
  at 119.88, have exact frame times and state their true rate.
* Good, because the check uses FFmpeg's own reduction, so it follows the reader wherever both
  run the same code.
* Bad, because each container needs its own rule, and a third container with a habit of its own
  needs a third.
* Neutral, because ProRes and FFV1 in Matroska at 59.94 and 119.88 keep FFmpeg's rate, as they
  did. `docs/what-it-reads.md` names this limit.

### Confirmation

`above_60_frames_per_second_every_frame_has_its_exact_time` in
`crates/seizurecheck-decode/tests/decode/times.rs` checks the rate and every frame time of the 16
fixtures at 100, 120,000/1,001 and 120 frames per second. The unit tests next to
`approximated_codec_rate` check the two Matroska durations at 120,000/1,001 and 60,000/1,001, the
MXF case, and the cases that keep FFmpeg's rate: a codec rate whose durations do not reduce to the
stated rate, half or twice the rate, a missing rate, a field-wrapped MXF track and another
container.

## Pros and Cons of the Options

### Take the codec's rate where FFmpeg's approximation of it explains the rate FFmpeg states

The decoder works out what FFmpeg's reader would state for the codec's rate in this container, and
takes the codec's rate when that is the rate FFmpeg states.

* Good, because a file only changes rate where the two rates are the same rate written two ways.
* Good, because it rests on facts FFmpeg already reads: the codec parameters and the time base.
* Bad, because it repeats the arithmetic of FFmpeg's Matroska reader, which a later FFmpeg could
  change. The fixture test would then fail.

### Take the codec's rate whenever it differs from the rate FFmpeg states

The decoder would prefer the rate in the codec parameters to FFmpeg's average in every container.

* Good, because it is one comparison for every container.
* Bad, because a codec header can state a rate the container overrides on purpose, such as a
  stream encoded at 50 fields stored as 25 frames, or a file whose container rate was set after
  encoding. Those files would change rate and frame times.

### Read the Matroska default duration and the MXF edit rate with a parser of seizurecheck's own

The decoder would read the track headers of both containers from the file's bytes and work out the
rate from them.

* Good, because the decoder would see the stored nanoseconds and the edit rate itself.
* Bad, because the nanoseconds of Matroska are cut off already, so the parser would still have to
  guess the rate from them.
* Bad, because it is a parser for facts FFmpeg already gives, against the rule of
  [ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md).

### Keep FFmpeg's rate and document it as a limit

The decoder would stay as it is, and `docs/what-it-reads.md` would name the two cases.

* Good, because nothing changes in the decoder.
* Bad, because a common rate of high frame rate video in a common container would keep frame times
  that drift from the true ones and a rate in the report that the file never stated.

## More Information

The fixtures are written by `crates/seizurecheck-decode/tests/fixtures/generate.sh` in the pinned
Alpine image with FFmpeg 8.1.4. FFmpeg 9.0.3, the version the decoder builds against, reads them
as described above.

Look at this record again if FFmpeg's Matroska reader stops reducing the default duration, or if
its list of common rates gains 120,000/1,001.
