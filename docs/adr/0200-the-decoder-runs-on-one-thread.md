---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The decoder runs on one thread

Narrowed by [ADR 0395](0395-frame-threaded-decoding-with-single-thread-fallback.md): callers may opt into frame threads for H.264, HEVC, VP9 and AV1 and fall back to one thread on any error.

Narrowed by [ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md): the same holds for
ProRes, where the memory holds the pictures of the threads.

## Context and Problem Statement

[ADR 0083](0083-decoders-run-bit-exact-with-frame-threads.md) let FFmpeg decode with frame
threads, one per processor: while seizurecheck takes one frame, other threads decode the frames after
it. A thread that finds damage logs it at a time of its own, and seizurecheck reads FFmpeg's log after
each call ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)). So the frame and the
byte a refusal names depended on the number of processors and on timing
([issue 177](https://github.com/martinfrancois/seizurecheck/issues/177),
[issue 188](https://github.com/martinfrancois/seizurecheck/issues/188)). Worse, a check of a time
range stops decoding after the margin after the range, and whether a thread had logged damage
in a frame after that point by then decided between a verdict and none. The same file with the
same options could get a verdict in one run and none in the next. How does the decoder run so
that a file gets the same outcome in every run and on every computer?

## Decision Drivers

* The same file and options give the same verdict, the same frames and the same message in every
  run, on any number of processors.
* Damage after the margin after a time range does not take the verdict away, as the command's
  specification says.
* A check of an ordinary file takes no longer than it does now.

## Considered Options

* One decoder thread
* Slice threads
* Frame threads, with the log read at a point that does not depend on timing
* Frame threads, and one thread from the first error on

## Decision Outcome

Chosen option: "One decoder thread", because it takes timing out of the decoding entirely, and a
whole check of three real clips took within 4% of the time it took with frame threads, on 24
processors and on 4. The command decodes on a thread of its own while the analysis runs on one
thread per processor
([ADR 0125](0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md)). The
analysis sets the speed, so that thread has time to spare even with a slower decoder, and the
frame threads only took processor time from the analysis.

`open_decoder` in `crates/seizurecheck-decode/src/ffi/mod.rs` asks FFmpeg for one thread. That also
holds dav1d, which decodes AV1, to one thread: FFmpeg hands it the same count. The bit-exact
flags and the plain inverse transform of ADR 0083 stay.

FFmpeg's VVC decoder does not go by the thread count alone. It keeps one frame in decoding per
processor, up to 16, and hands each frame out that many packets after it reads it
(`vvc_decode_init` in `libavcodec/vvc/dec.c`), so a refusal named another frame, and a check of a
time range got a verdict or none, depending on the number of processors. `open_decoder` asks it
for low delay, which keeps one frame in decoding. No other decoder in seizurecheck's FFmpeg build reads
the number of processors.

On one thread FFmpeg's Theora decoder reads an identification header that comes among the
packets of the frames, as the second of two Theora streams chained in an Ogg file brings it, and
keeps the colours of the header before where the new one states none (`vp3_decode_frame` and
`theora_decode_header` in `libavcodec/vp3.c`). With frame threads it refused such a header. So
seizurecheck refuses a Theora header among the packets as not read, before FFmpeg reads it. This closes
the Theora case of [issue 178](https://github.com/martinfrancois/seizurecheck/issues/178), which was
open on one processor before.

### Consequences

* Good, because FFmpeg logs damage while seizurecheck waits for the call that decodes the damaged
  packet, so a refusal names the same frame and byte in every run and on every computer.
* Good, because damage after the margin after a time range no longer refuses a check on a
  computer with many processors and lets one through on a computer with few.
* Good, because the decoder holds one decoded frame at a time, not one per processor.
* Neutral, because ADR 0197 refuses an H.264 stream with an alternative transfer characteristics
  message on key frames alone for a reason that one thread removes: one thread gives every frame
  the message's transfer function.
  [Issue 185](https://github.com/martinfrancois/seizurecheck/issues/185) is about reading such
  streams as HLG.
* Neutral, because the frames are the same: every pinned fixture digest and the frames of 553
  samples of FFmpeg's test suite are the same on one thread as on eight.
* Bad, because decoding alone takes 1.8 to 4.4 times as long. Once the analysis is faster than
  the decoder, frame threads would be worth weighing again, with a way to read their log that
  does not depend on timing.

### Confirmation

`crates/seizurecheck-decode/tests/decode/every_run.rs` decodes every fixture five times and requires
the same number of frames and the same error, and requires the damaged FFV1 fixture to stop at its third
frame in each of twenty runs. `damage_after_the_time_range_gets_the_same_verdict_in_every_run` in
`crates/seizurecheck-cli/tests/time_range.rs` checks a range that ends before a damaged frame eleven
times and requires the same verdict each time. `a_theora_header_in_the_packets_is_not_read` in
`crates/seizurecheck-decode/tests/decode/colour_descriptions.rs` refuses two chained Theora streams.

The four samples of issue 188 are FFmpeg's, not seizurecheck's, and no test runs them. The 60 runs
under More Information are the record issue 188 allows instead: on one thread each of them gave
one outcome, the same frame count and the same message. The VVC fixtures came later
([ADR 0620](0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md)). Their check
needs the low delay flag, as FFmpeg then logs the order count of a picture in the call that returns it.

## Pros and Cons of the Options

### One decoder thread

FFmpeg decodes each packet in the call that sends it or in the call that takes its frame.

* Good, because nothing runs at a time of its own, so there is nothing left to time.
* Good, because it is one setting.
* Bad, because the decoding takes longer, which the analysis hides today.

### Slice threads

The slices of one frame would be decoded in parallel, and the frame returned when all are done.

* Good, because the log of a frame is complete when the frame comes back.
* Good, because the AV1 and VP9 clips decoded twice as fast as on one thread. For AV1 that is
  dav1d's own threading, which FFmpeg hands the thread count to.
* Bad, because the lines of the slices of one frame can reach the log in any order, so the text
  of a message could still differ between runs.
* Bad, because most H.264 files have one slice per frame and gain nothing, and the whole check
  took as long as on one thread.

### Frame threads, with the log read at a point that does not depend on timing

seizurecheck would tie each log line to the packet it belongs to, or read the log only once the
decoder has finished the file.

* Good, because decoding alone would stay fast.
* Bad, because FFmpeg does not say which packet a worker thread is decoding when it logs: the
  log callback gets the worker's context, and the link from context to packet is inside
  `libavcodec/pthread_frame.c`.
* Bad, because a log read only at the end refuses damage after a time range, against the
  specification, and cannot name the frame of the damage.

### Frame threads, and one thread from the first error on

At the first error, seizurecheck would open the file again on one thread, decode and drop the frames
it had already handed on, and go on from there, so that the outcome would be that of one thread.

* Good, because an undamaged file would decode as fast as now.
* Bad, because it rests on frame threads giving the same frames and logging every error that one
  thread logs. The samples below show both, but no test can show it for every file.
* Bad, because it adds a second decoding path for damaged files, to save time that the whole
  check does not show.

## More Information

Measured on 2026-11-16 in the CI container, release build, FFmpeg 9.0.2 from build `v9.0.2-1`,
on a machine with 24 logical processors and other work running. The decoder's thread count was
set from outside for these runs only.

The fixtures of issues 177 and 188, 60 runs at each thread count. Each cell gives the frames
handed on before the refusal, and how many runs gave that:

| File | 1 thread | 2 threads | 8 threads |
| --- | --- | --- | --- |
| `damaged-data-ffv1.mkv` | 2 (60) | 2 (57), 1 (3) | 1 (46), 2 (2), 0 (12) |
| `FM1_FT_E.264` | 119 (60) | 119 (59), 118 (1) | 113 (57), 114 (3) |
| `RPS_D_ericsson_5.bit` | 24 (60) | 23 (55), 24 (5) | 18 (60) |
| `RPS_D_ericsson_6.bit` | 24 (60) | 23 (50), 24 (10) | 18 (60), with another byte in 3 |
| `MVHEVCS_B.bit` | 0, byte 0 (60) | 0, byte 9631 (60) | 0, four bytes from 38329 to 67379 |

Every run refused these five files. A refusal at a frame's own check, such as a change of the
picture size, named the same frame on any number of threads, and the byte of the last packet
read: further on with more threads.

FFmpeg's test samples with H.264 (137), HEVC (188), VP9 (226), AV1 (19) and MPEG-4 Part 2 (10)
video, once on one thread and five times on eight: 553 got frames to the end, with the same
frames, times and colour tags in all six runs. The other 27 were refused in all six; 16 of them
named another frame or byte on eight threads than on one, and one, `MVHEVCS_B.bit`, another byte
from run to run in those five.

A verdict against none, with `damaged-data-ffv1-at-frame-21.mkv`, whose 21st frame is damaged,
five runs of `seizurecheck --to` for each case:

| `--to` | 1 thread | 4 threads | one per processor (24) |
| --- | --- | --- | --- |
| 0.2 | pass (5) | pass (5) | pass (1), no verdict (4) |
| 0.7 | fail (5) | no verdict (5) | no verdict (5) |

`RPS_D_ericsson_5.bit` with `--to 0.62` passed on eight threads and got no verdict on 24, in 30
runs each. On one thread it passed with `--to 0.7` and below in every run.

FFmpeg's VVC test sample `POC_A_1.bit` in Matroska, with one byte changed in its 15th packet,
three runs each on 1, 4 and 24 processors: before low delay a refusal named frame 15, 12 and 1;
with it, frame 15 on each. The same stream five times over with its 45th packet damaged, at 1.76
seconds, and `seizurecheck --to 1.2`: before low delay a pass on 1 processor and no verdict on 24;
with it, a pass on each in three runs.

The cost, the fastest of three whole checks with `seizurecheck` in seconds, and decoding alone with
the `decode_speed` example:

| Clip | Frames | Check, frame threads | Check, 1 thread | Check on 4 processors, frame threads | Check on 4 processors, 1 thread | Decoding, frame threads | Decoding, 1 thread |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `big-buck-bunny-meadow-1080p60.mp4`, H.264 1080p | 482 | 19.97 | 19.68 | 35.60 | 35.54 | 0.80 s | 1.46 s |
| `cosmos-laundromat-4k-10bit.mp4`, AV1 2160p 10-bit | 204 | 39.94 | 41.35 | 75.23 | 75.03 | 2.76 s | 6.33 s |
| `Lightningstorm01.webm`, VP9, 199 s | 2833 | 40.83 | 38.85 | 69.94 | 69.19 | 2.88 s | 12.56 s |

The checks on 4 processors ran under `taskset -c 0-3`, which FFmpeg and the analysis both take as
the number of processors. `cargo xtask benchmark` measures the analysis on generated frames and
decodes nothing, so this change does not move it.
