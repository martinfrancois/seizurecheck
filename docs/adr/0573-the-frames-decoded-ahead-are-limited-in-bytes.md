---
status: accepted
date: 2026-12-24
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The frames decoded ahead are limited in bytes

Narrowed by [ADR 0684](0684-the-queues-of-the-first-pass-hold-one-batch.md): no pass gets a longer
queue of decoded frames any more, so this limit holds for all of them. The second test below is now
`more_frames_wait_for_the_analysis_where_they_fit`.

## Context and Problem Statement

The decoder runs on a thread of its own and hands its frames to the analysis through a queue
([ADR 0125](0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md)). Unless the
parallel schedule finds enough spare memory for the longer queue of
[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md),
this queue holds eight frames, whatever their size. An animated PNG of 7680 by 4320 pixels peaked at
4,316 MiB on four threads and at 5,633 MiB on one, 0.3 GB above the estimate of that time for video
that flashes over the whole frame. So the warning that memory may run short stayed away
([issue 824, the memory warning underestimates an 8K animated PNG on one thread](https://github.com/martinfrancois/seizurecheck/issues/824)).

The difference is 41.6 bytes per pixel, about seven frames of 6 bytes per pixel. On one thread the
analysis is slower than the decoder, so the queue fills. On four it is faster, and the queue stays
nearly empty. How does the peak stay below the estimate?

## Decision Drivers

* The second estimate covers the peak on any number of threads.
* No analysis gets slower at sizes in common use.
* A change of the queue changes no report.

## Considered Options

* Limit the queue in bytes
* Raise the estimate by the queue
* A queue of fewer frames at every size

## Decision Outcome

Chosen option: "Limit the queue in bytes", because it lowers the peak where the frames are large and
leaves the queue of every size up to 4096 by 2160 as it is.

Unless the parallel schedule grants the longer queue, this one holds up to eight frames, but no more
than 425 MB, the size of eight frames of 4096 by 2160 pixels at 6 bytes per pixel. That is the most a
decoded pixel takes. A frame of 7680 by 4320 pixels takes 199 MB, so the queue holds two. It always
holds at least one, however large, so that decoding and analysis still run side by side. While the
queue is full, the decoder holds one more finished frame, as before.

Peaks of the release build under the Trace proposal in one pass on 24 December 2026, `--no-html
--json`, one run each on a machine shared with other work. "Before" is the code of f05f5391 on main,
shortly before version 0.6.0. "After" also holds the changes of issues
[54](https://github.com/martinfrancois/seizurecheck/issues/54) and
[825](https://github.com/martinfrancois/seizurecheck/issues/825). Bytes per pixel are counted after the
change, above the 160 MB that every analysis holds. At that revision the estimate for video that
flashes over the whole frame counted 165. Since version 0.6.0 it counts 190 in a run with a report.
FFmpeg wrote both videos with the pictures of `crates/seizurecheck-cli/tests/eight_k.rs`, the animated
PNG with 10 frames and the HEVC clip with 60. The reports before and after are the same byte for byte.

| Video | Threads | Before | After | Bytes per pixel |
| --- | ---: | ---: | ---: | ---: |
| animated PNG, 7680 by 4320 | 1 | 5,279 MiB | 4,498 MiB | 137 |
| animated PNG, 7680 by 4320 | 4 | 4,311 MiB | 4,312 MiB | 131 |
| HEVC, 7680 by 4320 | 1 | 4,078 MiB | 3,796 MiB | 115 |
| HEVC, 7680 by 4320 | 4 | 4,093 MiB | 3,810 MiB | 116 |
| animated PNG, 3840 by 2160 | 1 | 1,537 MiB | 1,537 MiB | 175 |
| animated PNG, 3840 by 2160 | 4 | 1,182 MiB | 1,183 MiB | 130 |
| animated PNG, 1920 by 1080 | 1 | 394 MiB | 388 MiB | 119 |
| animated PNG, 1920 by 1080 | 4 | 306 MiB | 307 MiB | 78 |

The animated PNG that `eight_k.rs` itself writes took 5,633 MiB on one thread in the measurement of the
issue. How full the queue gets depends on how fast the decoder is beside the analysis, so this peak
varies.

At 3840 by 2160 pixels the queue keeps its eight frames. There the animated PNG on one thread was 10
bytes per pixel above the estimate of that revision, before and after the change, and is below that of
version 0.6.0.

### Consequences

* Good, because the peak at 7680 by 4320 pixels falls by up to six frames, 1.2 GB. In the runs above
  it fell by 0.8 GB for the animated PNG on one thread and 0.3 GB for the HEVC clip.
* Good, because every peak measured at 7680 by 4320 pixels is below the estimate, with 28 bytes per
  pixel to spare where it was 3. The animated PNG of the issue was not measured again.
* Good, because up to 4096 by 2160 pixels the queue does not change.
* Bad, because at larger sizes the decoder can work ahead less. Where the analysis is the slower part
  it waits for the analysis either way.
* Neutral, because the longer queue of 32 frames stays where the parallel schedule grants it.

### Confirmation

`the_frames_decoded_ahead_stay_within_their_bytes`,
`an_8k_video_gets_a_shorter_queue_unless_the_long_one_fits` and
`an_8k_video_is_set_up_with_the_shorter_queue` in `crates/seizurecheck-cli/src/run.rs`.

## Pros and Cons of the Options

### Limit the queue in bytes

The option chosen, described above.

* Good, because the queue takes at most 425 MB, unless a single frame is larger.

### Raise the estimate by the queue

Add 48 bytes per pixel to both estimates.

* Good, because the queue stays as it is.
* Bad, because every file would be refused or warned about earlier, also the ones whose queue stays
  empty.

### A queue of fewer frames at every size

Two frames, whatever their size.

* Good, because it is the simplest rule.
* Bad, because the queue evens out frames that take long to decode, and at 1920 by 1080 its eight
  frames take 100 MB at most.
