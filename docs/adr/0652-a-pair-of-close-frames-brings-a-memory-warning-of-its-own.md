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

The cause is one frame time. ISO 9241-391 merges flashes that are 1/65 s apart or closer. Video with even
frame times below 65 frames per second has no two frames that close. On SDR video ISO 9241-391 then
reads the count of Ofcom, which counts alike
([ADR 0123](0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md)). With the first pair of
frames that close it gets a count of its own (`part_from_stand_ins` in `analysis/counting.rs`), and keeps it
to the end of the file. The Trace proposal merges flashes too, but has a count of its own from the start.
Where a copy of the clip met the next one, two frames of a video at 60 frames per second were 15.33 ms
apart. How long the video is, and what moves in it, does not matter.

Such pairs are rare. Of 35 files of real footage and 54 recordings of broadcasts, all below 65 frames per
second, one has a pair: in `Arm-Stroboscope_RaumZeitPiraten.mp4` two frames are 3.91 ms apart. But a cut, a
joint or a dropped frame can leave one. How does the user hear of the memory they take?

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

* The analysis says before the first frame whether a rule set reads the count of another one, and how close
  two frames have to be to end that. It ends for no selection without ISO 9241-391, and on SDR video for
  none without Ofcom.
* The command compares the time of each frame it hands to the analysis with the time of the next one. At
  the first pair that close it warns when the memory isn't there. It warns only when the analysis started
  without a warning, and once. A run that starts again warns again only for pictures of another size: when a
  picture grows, a second warning gives the figures of the larger one.
* The estimate for such video allows 265 bytes per pixel more under all six rule sets than the second
  estimate, 1,745 with the flash maps in place of 1,480. That is a peak of 1,585 and 10%, rounded up to
  5, as ADR 0576 asks. A selection whose figures add up to less has a count for each rule set in them.
* Both programs count, the one of a release and the one built from source, whose allocator holds more on 24
  threads. Where a peak of either is 95% or more of the second estimate for one rule set, that estimate
  rises by the rule of ADR 0576. That is so for four of them, see the last table. Below 95% it stays: every
  small change of a peak would move it otherwise.
* The second estimate for all six rule sets with even frame times stays. Built from source they held 1,408
  bytes per pixel, 95% of it. The full parallel pass starts at twice this estimate, and would start later
  for everyone.
* A video with 65 frames per second or more has only such pairs, and gets the warning with its first two
  frames. The figure for each frame per second above 60 was measured on such video. Under all six rule sets it is
  larger than the 265 bytes from 81 frames per second on, so no warning comes that the start didn't give.
* The warning counts the pictures of several decoder threads. Those are there by then, while the warning
  at the start can leave them out: it comes only where the file then decodes on one thread
  ([ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md)).
* The fields of an interlaced file get no second warning of this kind, though their figures can differ. Nor
  does a further reading of a file whose picture shape or colours change partway.
* The full parallel pass keeps its start under all six rule sets. Under one of the four whose estimate rises
  it still starts at twice the estimate, so later than before. On a stated screen that is so for all six too,
  because WCAG 2.3.1 and the Trace proposal count once more there for each other field.

### Consequences

* Good, because under all six rule sets and the default viewing condition a video with even frame times below
  65 frames per second gets no warning it did not get before.
* Good, because of the 89 files above only the one with such a pair can get the new warning.
* Good, because the full parallel pass starts at the same memory as before there.
* Bad, because the second estimate rises for the four rule sets and for some selections with them, also for the
  release program, which holds less. At 1920 by 1080 that is up to 0.17 GB for one rule set, and 0.30 GB for
  ITU-R BT.1702-3, ISO 9241-391 and WCAG 2.3.1 together. On a stated screen it is 0.15 GB for all six. For a
  range of distances it is 0.40 GB for all six and up to 0.67 GB for fewer. At 3840 by 2160 it is four
  times as much. The full parallel pass starts later by twice that.
* Bad, because a ProRes file under these selections decodes on several threads only from that much more memory
  on, and no message says so.
* Bad, because the example in `docs/automatic-pipeline.md`, WCAG 2.3.1 and the Trace proposal with 4 GB, would
  now warn at 3840 by 2160, so it allows 5 GB.
* Bad, because the warning comes while the analysis runs. Whoever stops it then has lost the time.
* Bad, because the warning can come for nothing when a time range ends between the two frames.
* Neutral, because both estimates still go by the frame rate that the file states, and that is an average.
  A file that states 60 frames per second or less, but flashes at 120 for a while, can hold more than either
  counts: the stripes at 120 frames per second held 1,894 bytes per pixel.

### Confirmation

`a_pair_of_close_frames_warns_of_the_memory_it_takes_once_it_is_read` in
`crates/seizurecheck-cli/tests/cli.rs` holds the warning, on both sides of 1/65 s. In
`crates/seizurecheck-cli/src/run.rs` `two_close_frames_warn_once_and_only_among_the_frames_analysed` holds
that it comes once, and `a_rule_set_reads_the_count_of_another_one_only_where_both_count_alike` for which
rule sets. The unit tests of `memory.rs` hold the figures.

`ci/measure-memory.sh` draws the clips and measures the peaks below. Run it again, and set the figures by
the rule of ADR 0576, when the program gets another memory allocator and after a change to what the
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

This record narrows ADR 0572, ADR 0576 and ADR 0603.

Peaks on 26 December 2026, `--no-html --json`, in one pass, on a machine shared with other work. The clips are
the stripes of ADR 0572 in 10 bits at 60 frames per second, drawn by `ci/measure-memory.sh`. "Even" is the clip
with even frame times. In "one early frame" one frame comes 6 ms early, and in "joints" the clip of 2 s runs
three times in a row. Bytes per pixel are (peak less 160 MB) divided by the pixels of a frame, flash maps
included. The build from source uses the memory allocator of glibc. The Linux program of a release used that of musl
then. Now it uses mimalloc ([ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md)).
The release program was built from [state 2](../performance.md#states-of-the-code-between-070-and-100), which
lacks this change, the other one from this change.

All six rule sets:

| Clip | Picture | Length | Threads | Release program | Built from source |
| --- | --- | ---: | ---: | ---: | ---: |
| even | 1920 by 1080 | 2 s | 4 | 1,291 | 1,329 |
| the same | | 2 s | 24 | 1,305 | 1,408 |
| one early frame | 1920 by 1080 | 2 s | 4 | 1,451 | 1,475 |
| the same | | 2 s | 24 | 1,474 | 1,564 |
| joints | 1920 by 1080 | 6 s | 4 | 1,469 | 1,448 |
| the same | | 6 s | 24 | 1,469 | 1,635 |
| one early frame | 1280 by 720 | 2 s | 4 | 1,440 | not measured |
| the same | | 2 s | 24 | 1,464 | not measured |
| the same | | 6 s | 4 | 1,447 | not measured |
| the same | | 6 s | 24 | 1,468 | not measured |
| the same | | 60 s | 4 | 1,448 | not measured |

Other pictures and rates, release program, all six rule sets if the table says nothing else, 2 s on 4 and on
24 threads. The estimate is the one with two close frames where the clip has them:

| Clip | Picture | 4 threads | 24 threads | Estimate |
| --- | --- | ---: | ---: | ---: |
| one early frame | 640 by 360 | 1,150 | 1,187 | 1,745 |
| one early frame | 1080 by 1920 | 1,414 | 1,432 | 1,745 |
| one early frame, 30 frames per second | 1280 by 720 | 1,206 | 1,231 | 1,745 |
| 66 frames per second | 1280 by 720 | 1,490 | 1,417 | 1,745 |
| 120 frames per second | 1280 by 720 | 1,890 | 1,894 | 2,260 |
| 240 frames per second | 1280 by 720 | 2,485 | 2,494 | 3,820 |
| one early frame, screen of 509 by 286 mm seen from 711 mm | 1280 by 720 | 1,729 | 1,733 | 2,385 |
| the same, the Trace proposal alone | | 398 | 399 | 625 |
| the same screen seen from 500 to 711 mm | | 2,259 | 2,285 | 3,475 |
| the same, the Trace proposal alone | | 805 | 808 | 1,195 |
| even, PQ | 1280 by 720 | 1,199 | 1,212 | 1,480 |
| even, WCAG 2.3.1, ISO 9241-391, ITU-R BT.1702-3 and NHK/JBA | 1280 by 720 | 1,095 | 1,108 | 1,480 |

A longer clip holds hardly more. The 265 follow the build from source, which holds more. On the code of
8154e494 it held 1,585 on the joints, and with 10% that is 1,744. In the run above it held 1,635, 94% of the
estimate, so the figure stays.

Each rule set alone, the clip with one early frame at 1920 by 1080, on 4 and on 24 threads. The estimates have
a flash map:

| Rule set | Release program | Built from source | Second estimate before | Now |
| --- | ---: | ---: | ---: | ---: |
| ITU-R BT.1702-3 | 420, 420 | 424, 458 | 475 | 505 |
| Ofcom | 448, 448 | 455, 472 | 510 | 510 |
| WCAG 2.3.1 | 256, 256 | 263, 282 | 285 | 315 |
| ISO 9241-391 | 458, 459 | 478, 540 | 540 | 620 |
| Trace proposal | 205, 169 | 215, 220 | 225 | 245 |
| NHK/JBA | 471, 472 | 478, 496 | 545 | 545 |

The peak of ISO 9241-391 alone, built from source, moves from run to run on many threads. These are two or three
more runs of each:

| Clip | 4 threads | 12 threads | 24 threads |
| --- | ---: | ---: | ---: |
| one early frame | 471 to 473 | 490 to 512 | 512 to 527 |
| joints | 484 to 490 | 516 to 529 | 560 to 561 |

WCAG 2.3.1 and the Trace proposal count their figure once more for each other field on a stated screen, so those
estimates rise too, though they were high enough before.

The full parallel pass still fits where it starts. At 640 by 360 pixels on 24 threads that is 2.15 GB, and
the release program peaked at 0.62 GB on the even clip and at 0.66 GB on the one with an early frame.
