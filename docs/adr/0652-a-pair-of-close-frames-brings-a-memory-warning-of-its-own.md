---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pair of close frames brings a memory warning of its own

## Context and Problem Statement

The second memory estimate is there so that nobody's check is ended by the system without a warning. It
was measured on stripes that flash over the whole frame, with even frame times
([ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md)).
[Issue 1090](https://github.com/martinfrancois/seizurecheck/issues/1090) found the same stripes above it
when a clip was repeated with `ffmpeg -stream_loop`.

The cause is one frame time. ISO 9241-391 merges flashes that are 1/65 s apart or closer, and the Trace
proposal those within 15 ms. Video with even frame times below 65 frames per second has no two frames that
close, so both rule sets read the count of another rule set. With the first pair of frames that close, each
gets a count of its own (`part_from_stand_ins` in `analysis/counting.rs`), and keeps it to the end of the file.
Where a copy of the clip met the next one, two frames of a video at 60 frames per second were 15.33 ms
apart. How long the video is, and what moves in it, does not matter.

Such pairs are rare, but a cut, a joint or a dropped frame can leave one. How does the user hear of the
memory they take?

## Decision Drivers

* No clip measured goes over the estimate that a warning would have given.
* A warning means that memory may run short, so it does not come where the analysis fits.
* The parallel pass starts at twice the second estimate
  ([ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md)). A higher
  estimate takes it away from video that never needs the memory.

## Considered Options

* Warn when the first such pair is read
* Count such a pair in every second estimate
* Read all frame times before the analysis

## Decision Outcome

Chosen option: "Warn when the first such pair is read", because only the few videos with such a pair then
get a warning for it, and it still comes before the memory is taken.

* The command compares the time of each frame it hands to the analysis with the time of the next one. At
  the first pair that a selected rule set can merge flashes of, it warns when the memory for them isn't
  there. It warns only when the analysis started without a warning, and once.
* The estimate for such video allows 265 bytes per pixel more under all six rule sets than the second
  estimate, 1,745 with the flash maps in place of 1,480. That is the highest peak below and 10%, rounded
  up to 5, as ADR 0576 asks. The estimate for a few rule sets stays: it adds up the figures of each rule
  set, and those have a count of their own in them already.
* A video that states 65 frames per second or more has only such pairs, so its second estimate counts them
  from the start. The figure for each frame per second above 60 was measured on such video. From 81 frames
  per second on it is larger than the 265 bytes, and the estimate stays as it was.
* The parallel pass keeps its start at twice the second estimate for even frame times.

### Consequences

* Good, because a video with even frame times gets no warning it did not get before.
* Good, because the parallel pass starts at the same memory as before.
* Bad, because the warning comes while the analysis runs. Whoever stops it then has lost the time.
* Bad, because between 65 and 80 frames per second the second estimate rises, by 200 bytes per pixel at 65.

### Confirmation

`a_pair_of_close_frames_warns_of_the_memory_it_takes_once_it_is_read` in
`crates/seizurecheck-cli/tests/cli.rs` holds the warning, on both sides of 1/65 s. The unit tests of
`crates/seizurecheck-cli/src/memory.rs` hold the figures.

`ci/measure-memory.sh` draws the clips and measures the peaks below. Run it again, and set the figures by
the rule of ADR 0576, after a new version of the allocator mimalloc and after a change to what the
analysis keeps in memory.

## Pros and Cons of the Options

### Warn when the first such pair is read

The start of the analysis compares the second estimate for even frame times. The larger one is compared
only when the file turns out to need it.

* Good, because the times are read for the analysis anyway.
* Bad, because the user hears of it late, for a joint near the end of a film after most of the wait.

### Count such a pair in every second estimate

The figure for all six rule sets would rise from 1,480 to 1,745 bytes per pixel for every video.

* Good, because there is one estimate, and it comes at the start.
* Bad, because every video would warn between 3.3 and 3.8 GB of available memory at 1920 by 1080, and
  between 12.5 and 14.7 GB at 3840 by 2160, nearly always for nothing.
* Bad, because the parallel pass would start 1.1 GB later at 1920 by 1080, or its start would need a figure
  of its own.

### Read all frame times before the analysis

The command would go through the packets of the file first, as it does for a file whose picture size
changes.

* Good, because the warning would come at the start, and only for the files that need it.
* Bad, because it reads every file twice from the disk to find what hardly any has.
* Bad, because the frame times of the analysis come from the decoded frames
  ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)), so the packets can say
  something else.

## More Information

This record narrows ADR 0572 and ADR 0576.

Peaks on 26 December 2026, `--no-html --json`, in one pass, on a machine shared with other work. The clips
are the stripes of ADR 0572 in 10 bits at 60 frames per second, drawn by `ci/measure-memory.sh`. "Even" is
the clip with even frame times. In "one early frame" one frame comes 6 ms early, and in "joints" the clip
of 2 s runs three times in a row. Bytes per pixel are (peak less 160 MB) divided by the pixels of a frame,
flash maps included. The build from source uses the memory allocator of glibc, and was measured on the code
of 8154e494. The Linux program of a release uses musl and mimalloc, and was built from 50b3f8de.

All six rule sets:

| Clip | Picture | Length | Threads | Release program | Built from source |
| --- | --- | ---: | ---: | ---: | ---: |
| even | 1920 by 1080 | 2 s | 4 | 1,291 | not measured |
| the same | | 2 s | 24 | 1,305 | 1,344 in ADR 0576 |
| one early frame | 1920 by 1080 | 2 s | 4 | 1,451 | not measured |
| the same | | 2 s | 24 | 1,474 | not measured |
| joints | 1920 by 1080 | 6 s | 4 | not measured | 1,534 |
| the same | | 6 s | 24 | not measured | 1,585 |
| even | 1280 by 720 | 6 s | 8 | not measured | 1,343 |
| joints | 1280 by 720 | 6 s | 8 | not measured | 1,561 |
| one early frame | 1280 by 720 | 2 s | 4 | 1,440 | not measured |
| the same | | 2 s | 24 | 1,464 | not measured |
| the same | | 6 s | 4 | 1,447 | not measured |
| the same | | 6 s | 24 | 1,468 | not measured |

A longer clip holds hardly more. The figure follows the build from source, whose peak is higher: 1,585 and
10% are 1,744.

Each rule set alone, the clip with one early frame at 1920 by 1080, release program:

| Rule set | 4 threads | 24 threads | Second estimate with a flash map |
| --- | ---: | ---: | ---: |
| ITU-R BT.1702-3 | 420 | 420 | 475 |
| Ofcom | 448 | 448 | 510 |
| WCAG 2.3.1 | 256 | 256 | 285 |
| ISO 9241-391 | 458 | 459 | 540 |
| Trace proposal | 205 | 169 | 225 |
| NHK/JBA | 471 | 472 | 545 |

The Trace proposal on 4 threads is 4 bytes above its peak in ADR 0576 and 20 below its estimate. Two runs
differ by as much, so its figure stays.

The full parallel pass still fits where it starts. At 640 by 360 pixels on 24 threads that is 2.15 GB, and
the release program peaked at 0.62 GB on the even clip and at 0.66 GB on the one with an early frame.
