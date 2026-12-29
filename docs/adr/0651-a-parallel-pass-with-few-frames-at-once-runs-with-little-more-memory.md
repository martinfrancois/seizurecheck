---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A parallel pass with few frames at once runs with little more memory

Narrowed by [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md):
parallel replay reads 8 frames ahead per reader. After the small pass there are 2 readers (up to 16
decoded frames instead of up to 64), after the full pass up to 3 (up to 24).

Narrowed by [ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md): the small pass starts from 175 bytes
per pixel above the estimate for video with two close frames, not from 145, because the Linux programs take more
memory with their new allocator. The text and the first table below have the new start.

## Context and Problem Statement

[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) and
[ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md) describe two
ways to analyse a file. In one pass every frame is measured in detail at once. The parallel pass holds
patterns against bounds first, measures only the frames in detail that the bounds leave open, and so
goes several times faster. It asks for twice the second estimate and the frames it queues: under all six
rule sets at 1920 by 1080 for 12.0 GB of available memory on four threads and 16.8 GB on 24. A computer
with 8 GB never gets it, and one with 16 GB often doesn't
([issue 1063](https://github.com/martinfrancois/seizurecheck/issues/1063)).

A large part of that memory is for frames held at the same time: up to 20 in one batch, 16 before the
analysis, 8 behind the decoder and 48 whose patterns are still held against bounds. How can a computer with
less memory analyse faster?

## Decision Drivers

* The results stay the same.
* What the pass holds stays below the memory from which it starts.
* Ordinary video gets faster on a computer with 8 or 16 GB.

## Considered Options

* A second, small parallel pass with few frames at once
* A lower limit for the parallel pass as it is
* Fewer frames at once in the parallel pass, whatever the memory
* Two ways, as before

## Decision Outcome

Chosen option: "A second, small parallel pass with few frames at once", because it takes little more
memory than one pass and is 3 to 10 times faster on ordinary video with patterns to measure.

It analyses at most 4 frames together, lets 4 wait for the analysis, decodes 4 ahead and lets 8 wait for
their pattern bounds on 2 threads, and on more only while the analysis waits for them. It keeps no recent
frames and no pictures for the HTML report in memory. It starts from the estimate for video with two close
frames ([ADR 0652](0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md)) and 175 bytes per
pixel, with the pictures of the decoder threads as in
[ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md). The
full parallel pass starts where it did. Under all six rule sets at up to 60 frames per second:

| Picture | Second estimate | Small parallel pass from | Full one on 4 threads from |
| --- | ---: | ---: | ---: |
| 1280 by 720 | 1.52 GB | 1.93 GB | 5.53 GB |
| 1920 by 1080 | 3.23 GB | 4.14 GB | 12.03 GB |
| 3840 by 2160 | 12.44 GB | 16.09 GB | 47.17 GB |

The 175 follow the rule of ADR 0576: the highest peak of the small pass, 10% higher, lies at most 173 bytes
per pixel above the estimate it starts from, and the result is rounded up to 5. NHK/JBA alone comes that close,
on 24 threads with the allocator of ADR 0661 and a picture that gets larger partway. Until then it was 145, from
the peaks of all six rule sets with even frame times, counted from the second estimate. With even frame times all
six now have more to spare, because they start from the higher estimate for close frames.

Under all six rule sets two close frames add 265 bytes per pixel, and that is counted before the pass
starts. The small pass must not run out of memory where one pass would not, and a pair of such frames can
come at any time. On video with them it held up to 1,709 bytes per pixel, and up to 1,727 with the
allocator of ADR 0661 and a picture that gets larger partway. With 10% that is 1,900, below the 1,920 from which it
starts, so the warning of ADR 0652 never comes in the small pass.

The small pass needs what the parallel pass needs: four threads, the whole file, progressive SDR or sRGB
pictures and a rule set that measures patterns. WCAG 2.3.1 and the Trace proposal measure none, and
nothing changes under them alone.

Both parallel passes now give the buffers of the first reading back before frames are read again one
after the other. On more than 7 threads, where stretches are read side by side, that was done already.

### Consequences

* Good, because at 1920 by 1080 a computer with 8 GB analyses ordinary video 3 to 9 times faster
  under all six rule sets, and holds at most 0.7 GB more. A real video that flashes a lot held 1.3 GB
  more and took half the time.
* Good, because the results stay the same: the JSON reports and exit codes were equal wherever a clip below
  ran in both ways.
* Bad, because one clip that was drawn for a test gets about twice as slow: red that flickers over the
  whole frame at 30 frames per second takes 33 seconds in place of 15 on four threads. The full parallel
  pass takes as long, so this isn't new, but it now also happens with less memory.
  [ADR 0609](0609-the-red-check-leaves-out-a-proof-that-can-spare-little.md) has since made both passes
  faster there. What is left has another cause, see
  [issue 1084](https://github.com/martinfrancois/seizurecheck/issues/1084) and
  [issue 1106](https://github.com/martinfrancois/seizurecheck/issues/1106).
* Bad, because the stripes under ISO 9241-391 alone take about a tenth longer at 1920 by 1080 on 8 threads
  and a little longer on 24.
* Bad, because a ProRes file with enough memory for the small pass, but not for the pictures of several
  decoder threads on top, decodes on one thread where it decoded on several before. At 1920 by 1080 under
  all six rule sets that is from 4.14 to 4.21 GB on 4 threads and to about 4.41 GB from 18 threads on.
* Bad, because there are three ways through a file, and a change of the analysis has to keep them equal.
* Neutral, because on 8 and more threads up to 16 decoded frames wait for the detailed replay. The peaks
  below were measured with up to 64.
* Neutral, because the estimates, the refusal and the warning stay as they were.

### Confirmation

In `crates/seizurecheck-cli/src/run.rs`
`the_small_parallel_pass_starts_a_little_above_the_estimate_for_two_close_frames` and
`one_standard_uses_pattern_bounds_only_when_their_memory_fits` hold the limits, and
`with_less_memory_the_parallel_schedule_holds_few_frames` the queues.
`a_batch_holds_no_more_frames_than_the_options_allow` in the core holds the batches.
`a_replay_one_stretch_after_the_other_settles_after_the_buffers_are_released` proves that the detailed
replay still settles every stretch after the buffers are given back, and
`crates/seizurecheck-core/tests/agreement.rs` compares the results of this way with those of every other.
A change that moves the memory of the small pass measures the stripes below again.

## Pros and Cons of the Options

### A second, small parallel pass with few frames at once

The parallel pass runs with short queues and small batches when the memory is not enough for the full
one.

* Good, because it reaches nearly the speed of the full pass on four threads on the short clips below. On a
  video of five minutes, larger batches and longer queues were a fifth faster.
* Bad, because its limit has to be measured apart.

### A lower limit for the parallel pass as it is

The parallel pass at the limit holds about half of what it asks for, so it could ask for less.

* Good, because nothing has to be added.
* Bad, because it still holds 5.4 GB at 1920 by 1080 on a flashing video, too much for a computer with
  8 GB.

### Fewer frames at once in the parallel pass, whatever the memory

The small pass takes the place of the full one on every computer.

* Good, because there is one parallel pass.
* Bad, because on 8 threads *Tears of Steel* then takes 1.6 to 1.7 seconds in place of 1.3 to 1.4, and a
  computer with much memory loses speed for nothing.

### Two ways, as before

Below the limit of the full parallel pass every frame is measured in detail once.

* Good, because nothing has to be kept equal.
* Bad, because a computer with 8 GB takes several times as long as it needs.

## More Information

This record narrows ADR 0394, ADR 0572 and ADR 0576.

Measured on 26 December 2026 with a release build on the code of 8154e494 and settings for each limit,
`--no-html --json`, on an Intel Core Ultra 9 285. Each table gives the threads. Every run of a clip gave the
same JSON report and exit code. Where one time is given, the clip ran once. "Shared" means that other work
ran on the same processors. A peak is the resident memory in GB of 1,000,000,000 bytes.

All six rule sets, 1920 by 1080 if the table says nothing else, seconds and peak:

| Clip | Threads | One pass | Small parallel pass | Full parallel pass |
| --- | ---: | --- | --- | --- |
| *Tears of Steel*, 1280 by 534, 24 per second | 4 | 19.2 to 19.7 s, 0.44 GB | 2.0 to 2.1 s, 0.53 GB | 2.0 to 2.1 s, 0.85 GB |
| the same | 8 | 17.0 to 17.3 s, 0.45 GB | 1.6 to 1.7 s, 0.55 GB | 1.3 to 1.4 s, 0.86 GB |
| *Sintel*, 1280 by 544, 24 per second | 4 | 5.3 to 5.4 s, 0.31 GB | 1.3 to 1.4 s, 0.51 GB | 1.3 s, 0.77 GB |
| the same | 8 | 3.8 to 3.9 s, 0.32 GB | 1.1 to 1.2 s, 0.51 GB | 1.0 s, 0.78 GB |
| fast cuts, 24 per second, shared | 4 | 42 s, 1.21 GB | 4.8 s, 1.58 GB | 4.4 s, 2.41 GB |
| fast cuts, 30 per second | 4 | 30 to 36 s, 1.98 GB | 9.4 to 9.8 s, 2.50 GB | 8.5 to 10.3 s, 2.58 GB |
| the same | 8 | 33 s, 1.98 GB | 6.8 to 7.2 s, 2.65 GB | 6.9 to 7.1 s, 3.19 GB |
| meadow, 60 per second | 4 | 67 to 76 s, 2.24 GB | 20 to 23 s, 2.18 GB | 20 to 23 s, 2.45 GB |
| the same | 8 | 60 s, 2.24 GB | 15 s, 2.28 GB | 15 to 16 s, 3.55 GB |
| flashing video, 24 per second | 4 | 112 s, 1.55 GB | 53 s, 2.78 GB | not measured |
| the same | 8 | 83 s, 1.55 GB | 37 s, 2.87 GB | not measured |
| stripes, 60 per second, shared | 4 | 116 s, 2.88 GB | 73 s, 3.08 GB | not measured |
| the same | 8 | 76 s, 2.86 GB | 60 s, 3.17 GB | not measured |
| red flicker, 30 per second | 4 | 15 s, 2.06 GB | 33 s, 2.10 GB | 32 s, 2.42 GB |
| the same | 8 | 10.5 s, 2.06 GB | 23 s, 2.11 GB | 23 s, 2.41 GB |

The stripes are in 10-bit 4:4:4, the other clips in 8-bit 4:2:0. The flashing video is a real file that
can't be shared. ADR 0576 measured it at 5.4 GB in the full
parallel pass on four threads. The stripes peaked at 3.22 GB in the small pass on 12 threads and 3.19 GB
on 24, 1,476 and 1,461 bytes per pixel without the fixed 160 MB.

Where the estimate counts more than usual, all six rule sets on the stripes at 1280 by 720, each run once on
shared processors:

| Clip | Threads | One pass | Small parallel pass | Starts from |
| --- | ---: | --- | --- | ---: |
| 120 frames per second | 4 | 85 s, 1.91 GB | 73 s, 1.83 GB | 2.38 GB |
| the same | 24 | 60 s, 2.00 GB | 47 s, 1.93 GB | 2.38 GB |
| 60 per second, screen of 509 by 286 mm seen from 711 mm | 4 | 48 s, 1.64 GB | 38 s, 1.65 GB | 2.49 GB |
| the same | 24 | 29 s, 1.65 GB | 25 s, 1.70 GB | 2.49 GB |
| the same screen seen from 500 to 711 mm | 4 | 54 s, 2.12 GB | 51 s, 2.15 GB | 3.50 GB |
| the same | 24 | 33 s, 2.16 GB | 26 s, 2.23 GB | 3.50 GB |

One rule set alone on the stripes, which hold the most, one pass and then the small one:

| Rule set | 4 threads | 24 threads |
| --- | --- | --- |
| ITU-R BT.1702-3 | 1.03 GB, 1.20 GB | 1.04 GB, 1.18 GB |
| Ofcom | 1.08 GB, 1.25 GB | 1.11 GB, 1.27 GB |
| ISO 9241-391 | 1.13 GB, 1.29 GB | 1.21 to 1.29 GB, 1.37 to 1.45 GB |
| NHK/JBA | 1.12 GB, 1.28 GB | 1.18 GB, 1.35 GB |

One rule set alone on ordinary video, four threads, seconds and peak in one pass and then the small one:

| Rule set | *Tears of Steel* | Fast cuts, 30 per second |
| --- | --- | --- |
| ITU-R BT.1702-3 | 7.6 s, 0.18 GB; 1.2 s, 0.24 GB | 13.2 s, 0.65 GB; 3.7 s, 0.83 GB |
| Ofcom | 7.9 s, 0.18 GB; 1.0 s, 0.26 GB | 13.8 s, 0.62 GB; 3.4 s, 0.94 GB |
| ISO 9241-391 | 7.7 s, 0.19 GB; 1.2 s, 0.21 GB | 14.4 s, 0.64 GB; 3.7 s, 0.74 GB |
| NHK/JBA | 8.6 s, 0.20 GB; 1.8 s, 0.24 GB | 16.0 s, 0.75 GB; 4.7 s, 0.91 GB |

The Linux programs of a release used the allocator of musl then. Now they use mimalloc
([ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md)). One that was built from version 0.7.0 with an
earlier form of this change ran the clips below in one pass and in the small one, with the same JSON reports and
exit codes. After that the pass got the start of 145 bytes per pixel, and other changes to the program came under
it. The last column has that start, not the present one. All in 10-bit 4:4:4, the flashing video converted to that
and to 640 by 360. They ran on shared processors, once each and under ISO 9241-391 alone twice:

| Clip | Threads | One pass | Small parallel pass | Starts from |
| --- | ---: | --- | --- | ---: |
| stripes, 1280 by 720, 60 per second, all six rule sets | 4 | 37 s, 1.35 GB | 33 s, 1.39 GB | 1.90 GB |
| the same | 24 | 29 s, 1.35 GB | 22 s, 1.38 GB | 1.90 GB |
| the same as ProRes, several decoder threads in the small pass | 4 | 51 s, 1.35 GB | 39 s, 1.39 GB | 1.93 GB |
| the same | 24 | 38 s, 1.35 GB | 30 s, 1.41 GB | 2.05 GB |
| the stripes under ISO 9241-391 and NHK/JBA together | 24 | 33 s, 0.94 GB | 23 s, 0.98 GB | 1.32 GB |
| flashing video, 640 by 360, 24 per second, all six rule sets | 4 | 24 s, 0.25 GB | 11 s, 0.24 GB | 0.60 GB |
| the same | 8 | 18 s, 0.25 GB | 7 s, 0.24 GB | 0.60 GB |
| the same | 24 | 20 s, 0.26 GB | 8 s, 0.25 GB | 0.60 GB |
| stripes, 1920 by 1080, 60 per second, ISO 9241-391 alone | 8 | 31 to 36 s, 1.10 GB | 35 to 40 s, 1.27 GB | 1.75 GB |
| the same | 24 | 28 s, 1.10 GB | 29 to 30 s, 1.27 GB | 1.75 GB |

At 1920 by 1080 on 24 threads under all six rule sets the same program held 3.10 GB in the small pass on
the stripes and 2.48 GB on the flashing video, 1,416 and 1,121 bytes per pixel. With glibc the flashing
video was not run on 24 threads.

At 3840 by 2160 a real clip of a forest at 60 frames per second ran in the small pass on 12 threads under
all six rule sets, with the same program: 23 seconds and 9.10 GB, 1,078
bytes per pixel, of the 15.84 GB from which the pass started then. The first 210 frames ran in both ways on four
threads with the same JSON report and exit code: 199 seconds and 8.14 GB in one pass, 61 seconds and 8.51 GB
in the small one. The stripes were not run at this size. By their figure at 1920 by 1080 they would hold
12.4 GB, and with two close frames 14.3 GB.

Not measured in the small pass: 7680 by 4320 pixels, more than 120 frames per second, three to five rule
sets together, runs with an HTML report, and the programs for macOS and Windows. The small pass keeps no
pictures for the report in memory and reads them again afterwards, as one pass does.

A video of 302 seconds, the fast cuts at 24 frames per second again and again, took 358 seconds in the
small pass on four threads and peaked at 2.98 GB, below the 4.08 GB from which it started then. With batches of
up to 20 frames and longer queues in place of the short ones it took 289 seconds and 3.36 GB. The memory stayed level
after the first 30 seconds. It is more than on the short clip, probably because nearly all its frames are
analysed one by one after an early scene change, for which the counts are kept in a larger form
([issue 1084](https://github.com/martinfrancois/seizurecheck/issues/1084)).

The stripes with two close frames, all six rule sets, 1920 by 1080, 60 frames per second: the clip of 2 s
three times in a row, whose joints bring such pairs. The JSON reports were the same.

| Program | Threads | One pass | Small parallel pass |
| --- | ---: | --- | --- |
| built from source, glibc | 4 | 227 s, 3.34 GB | 208 s, 3.50 GB |
| the same | 24 | 188 s, 3.45 GB | 167 s, 3.70 GB |
| Linux program of a release, musl | 24 | 262 s, 3.25 GB | not measured |

This was not measured at another picture size. With the clip six times in a row the Linux program held
3.41 GB in the small pass on 4 threads and 3.48 GB on 24.
