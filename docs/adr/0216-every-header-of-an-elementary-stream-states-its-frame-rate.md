---
status: accepted
date: 2026-11-16
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Every header of an elementary stream states its frame rate

## Context and Problem Statement

[ADR 0208](0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md) gives an H.264 or
HEVC elementary stream the frame rate FFmpeg's decoder read while FFmpeg opened the file, and
refuses one for which it read none. Two cases were left open:

* An AV1 stream in the low overhead bitstream format (`.obu`), which stores no frame times
  either ([issue 204](https://github.com/martinfrancois/seizurecheck/issues/204)). FFmpeg's reader
  states 25 frames per second (`av1_read_header` in `libavformat/av1dec.c` at FFmpeg 9.0.2), and
  its parser times the frames by the timing information of the sequence header where the header
  has one (`av1_parser_parse` in `libavcodec/av1_parser.c`). libaom and SVT-AV1 write none, so
  seizurecheck analysed their streams at 25 frames per second whatever rate they were made at.
* A stream in which a later header states no rate, or the first ones state none and a later one
  does ([issue 206](https://github.com/martinfrancois/seizurecheck/issues/206)). FFmpeg's parser
  times each frame by the header the frame uses and keeps the rate it had where that header
  states none; before any header stated one, the frames are 1/25 s apart
  (`compute_frame_duration` in `libavformat/demux.c`). An HEVC stream made at 50 frames per
  second whose first 10 frames had no timing information got those frames 1/25 s apart, and
  seizurecheck analysed them.

How should seizurecheck time an AV1 elementary stream, and what should it do with a stream in which some
headers state a rate and others do not?

## Decision Drivers

* A frame time seizurecheck uses must be one the file gives, not one a reader makes up
  ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)).
* A stream timed at a lower rate than its own spreads its flashes apart, the side where a pass
  can be wrong.
* seizurecheck has no option to give a frame rate
  ([ADR 0208](0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md)).
* seizurecheck already reads every parameter set and sequence header of these codecs for the colours
  they describe
  ([ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md),
  [ADR 0196](0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md)).

## Considered Options

* Read whether each header states a rate, and refuse a stream with one that does not
* Refuse only a stream whose first headers state no rate
* Time the frames of a header without a rate by the rate of another header

## Decision Outcome

Chosen option: "Read whether each header states a rate, and refuse a stream with one that does
not", because then every frame time of such a stream comes from a rate the stream states.

* AV1 in the low overhead bitstream format is treated as H.264 and HEVC elementary streams are
  in [ADR 0208](0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md): its frame
  rate is the one FFmpeg's parser took from the timing information, and a stream whose headers
  state none gets no verdict, with the same message.
* In these three kinds of streams, seizurecheck reads every header it already reads for the colours
  and refuses the stream once one states no rate:
  * an H.264 sequence parameter set, by `timing_info_present_flag` and a tick and a time scale
    above 0;
  * the sequence parameter set an HEVC slice of the base layer reaches, by the timing
    information of its video parameter set where that has one and of its own video usability
    information otherwise, read in the order FFmpeg reads it where the default display window
    looks wrong or the timing information is cut short;
  * an AV1 sequence header, by timing information with a display tick, a time scale and
    `equal_picture_interval`. Without an equal interval FFmpeg takes the rate of the ticks, which
    is not one of the frames, and a reduced header, of a still picture, has no timing
    information.
* Ticks and time scales count only where FFmpeg's parser takes a rate from them: it holds them
  in signed 32-bit numbers for HEVC, doubles the H.264 tick in 32 bits, and takes no AV1 rate
  whose reduced fraction does not fit in signed 32 bits.
* A header seizurecheck cannot read as far as its rate states none.
* A stream whose headers state different rates keeps the frame times FFmpeg gives each part, and
  `VideoInfo::frame_rate` stays the rate FFmpeg read while it opened the file.
* In a container that stores the times, nothing changes.
* The fixtures `av1-bare.obu` and the joined `.obu` colour fixtures get timing information of 25
  frames per second from FFmpeg's `av1_metadata` filter; their decoded frames did not change.
* `mkvmerge` 99.0 wrapped the refused AV1 stream with `--default-duration 0:30fps` and the joined
  HEVC stream with `0:50fps`, and seizurecheck read them at those rates.

### Consequences

* Good, because no frame of an H.264, HEVC or AV1 elementary stream is timed at 25 frames per
  second unless a header states that rate, except in the two crafted cases below.
* Bad, because every AV1 elementary stream from libaom or SVT-AV1 at their default settings, and
  every stream joined from parts with and without timing information, needs a second tool before
  seizurecheck checks it.
* Bad, because an H.264 sequence parameter set that no slice uses still counts. seizurecheck does not
  follow which set each H.264 slice uses for this, as it does not for the colours.
* Bad, because FFmpeg also reads the timing information of an HEVC set again from the place of
  the default display window flag where the bitstream restriction has fewer than 8 bits left or
  the rest of the video usability information runs past the end of the set (`decode_vui` in
  `libavcodec/hevc/ps.c`), and seizurecheck does not read that far. A complete set has more bits
  left in both places, so only a set cut short or crafted does this, and its rate may count
  either way.
* Bad, because a parameter set of a layer above the base layer replaces the rate of the base
  layer's set with the same number, as it does for the colours, while FFmpeg's parser passes over
  such sets (`hevc/parser.c`). Only a crafted stream reuses the number with another rate.

### Confirmation

In `crates/seizurecheck-decode/tests/decode/times.rs`,
`an_elementary_stream_states_the_frame_rate_its_headers_give` and
`an_elementary_stream_at_30_frames_per_second_has_frames_one_thirtieth_of_a_second_apart` read
`av1-at-30.obu`, `an_elementary_stream_that_states_no_frame_rate_is_refused` reads
`av1-without-a-frame-rate.obu`, and
`an_elementary_stream_with_a_header_that_states_no_frame_rate_is_not_read` reads
`unproven-frame-rate-after-none.hevc` and `unproven-no-frame-rate-after-one.hevc`. Unit tests in
`h264.rs`, `hevc.rs`, `av1.rs` and `stated_rates.rs` read the timing fields of each header and
the bounds of FFmpeg's parsers.

## Pros and Cons of the Options

### Read whether each header states a rate, and refuse a stream with one that does not

seizurecheck reads the timing fields of every header it reads for the colours, and refuses the stream
once one states no rate.

* Good, because every frame time comes from a stated rate.
* Good, because the headers are read where seizurecheck reads their colours.
* Bad, because a stream that a player would show at the right rate after one bad header gets no
  verdict.

### Refuse only a stream whose first headers state no rate

seizurecheck would keep the check of ADR 0208, which looks at the rate FFmpeg read while it opened
the file.

* Good, because nothing more is read.
* Bad, because a stream whose later headers state a rate is analysed with its first frames 1/25 s
  apart, and one that drops the rate later keeps the old rate without a word.

### Time the frames of a header without a rate by the rate of another header

seizurecheck would give the frames of such a header the rate of the header before or after it.

* Good, because more streams get a verdict.
* Bad, because the stream states no rate for those frames, and the rate seizurecheck would pick is a
  guess.

## More Information

The trials above used FFmpeg 8.1.3, libaom, SVT-AV1 and x265 in the Alpine image
of `crates/seizurecheck-decode/tests/fixtures/generate.sh`. The trial files were scratch files and are
not in the repository.
