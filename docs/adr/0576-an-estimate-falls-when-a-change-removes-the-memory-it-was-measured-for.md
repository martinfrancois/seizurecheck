---
status: accepted
date: 2026-12-25
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An estimate falls when a change removes the memory it was measured for

Narrowed by [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md):
a small parallel pass runs with little more memory than the second estimate, below the limit given here
for the full one.

Narrowed by [ADR 0652](0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md): the peaks of
the second estimate are those of video with even frame times, and from two close frames on more is counted.
The figures of ITU-R BT.1702-3, WCAG 2.3.1, ISO 9241-391 and the Trace proposal in the second estimate rose
there, and with them the estimates on a stated screen. A second estimate now rises only once a peak reaches 95%
of it.

## Context and Problem Statement

Two changes took memory away from an analysis in one pass.
[ADR 0570](0570-pixels-that-turned-together-share-one-red-history.md) lets pixels that turned together
share one red history.
[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
made the flash maps smaller and changed how freed memory goes back to the system. Under all six rule
sets the stripes behind the second estimate held 1,506 bytes per pixel in version 0.6.0 and hold 1,344
now. The estimate still counts 1,665 with the flash maps, 24% more than the program holds, so the
command warns on machines where the analysis fits.

The rule of
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) is that a figure
is the highest peak measured, 10% higher and rounded up to 5 bytes per pixel, and that a figure that is
already higher stays. By its last part no estimate could ever follow the program down.

The peaks of that record and of
[ADR 0534](0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md) were taken on
four threads. On 24 threads most rule sets hold more, and the Trace proposal holds the most on four.
Its second estimate was too low: the stripes hold 201 bytes per pixel, and it counted 190. On a stated
screen both its estimates were too low
([ADR 0574](0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md)). When does a figure
fall, and on how many threads is a peak taken?

## Decision Drivers

* No clip measured goes over the second estimate, because above it there is no warning.
* A warning means that memory may run short, so it does not come where the analysis fits.
* A figure does not move up and down with the noise between two runs.

## Considered Options

* A figure falls only when a change removed its memory, and the peak is the highest from one to 24 threads
* Every figure follows the latest peaks
* A figure never falls

## Decision Outcome

Chosen option: "A figure falls only when a change removed its memory, and the peak is the highest from
one to 24 threads", because the estimate then follows a change of the program and nothing else.

* A figure falls when a change removed memory that the figure was measured for, and the new estimate is
  at least 5% lower. The change measures the clips with the highest peaks again and records them.
* In every other case the rule of ADR 0572 stays: a figure that is already higher stays.
* A peak is the highest of all runs on one, four and 24 threads.

This time every figure is set anew from one series of measurements, and the 5% don't apply. The figure
for the flash maps changes, and every other figure is what remains of an estimate without it. Each
estimate is 10% above its highest peak, rounded up to 5 bytes per pixel.

| Figure in `memory.rs`, bytes per pixel | Before | Now |
| --- | ---: | ---: |
| flash map of a rule set | 15 | 5 |
| flash maps, the most for all rule sets | 60 | 20 |
| second estimate, each frame per second above 60, for each rule set | 10 for any | 4 |
| the same, the most for all rule sets | 10 | 13 |

An estimate for one rule set counts 50 bytes that every rule set shares, the figure of the rule set and
its flash map:

| Rule set | First estimate, highest peak | Figure before | Figure now | Second estimate, highest peak | Figure before | Figure now |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| ITU-R BT.1702-3 | 288 | 255 | 265 | 430 | 420 | 420 |
| Ofcom | 312 | 280 | 290 | 461 | 475 | 455 |
| WCAG 2.3.1 | 153 | 100 | 115 | 256 | 235 | 230 |
| ISO 9241-391 | 343 | 315 | 325 | 487 | 455 | 485 |
| Trace proposal | 73, range 287 | 15 | 45 | 201 | 125 | 170 |
| NHK/JBA | 333 | 305 | 315 | 495 | 465 | 490 |
| all six, the most | 1,029 | 1,095 | 1,115 | 1,344 | 1,605 | 1,460 |

With the flash maps the first estimate for all six rule sets falls from 1,155 to 1,135 bytes per pixel,
and the second from 1,665 to 1,480.

The Trace proposal counts its figure once more for each other 10 degree field, so its first figure comes
from the range of distances: the fast cuts held 287 bytes per pixel there, and six times 45 with the
shared part and the flash map are 325.

The analysis keeps a flash map for each way it counts the transitions of a rule set, 1.25 bytes per
pixel since ADR 0642. One rule set has up to four of them, and NHK/JBA six in PQ and HLG video, because
it measures that with two sets of numbers at first. All six have up to 16, at most 20 bytes per pixel. The
2.5 bytes that NHK/JBA counts too few there are inside the 10%. The maps of other fields are counted
with the figure of those fields. Above 254 frames per second a map takes 4 bytes per pixel, 64 for 16
maps, and the second estimate counts more than 770 there for the frame rate of one rule set and more than
2,500 for all six.

Each frame per second above 60 follows the same rule at 120 frames per second, where the memory grows
fastest. All six rule sets held 2,029 bytes per pixel, so 13 for each frame per second are needed above
the 1,480. One rule set alone needs at most 3.1, for ISO 9241-391, so each counts 4 and all together at
most 13. ADR 0534 took 10 for any selection from all six together and had not measured one rule set.
Four is also what the first estimate adds, so the second never lies below the first.

Under all six rule sets, at up to 60 frames per second and with a report, the second estimate is now
3.3 GB in place of 3.7 at 1920 by 1080, and 12.5 GB in place of 14.0 at 3840 by 2160. The first stays at
2.6 GB and falls from 9.8 to 9.6.

### Consequences

* Good, because at up to 60 frames per second fewer files draw the warning under all six rule sets, by
  default and on a stated screen.
* Good, because the Trace proposal alone no longer goes over its second estimate, by default or on a
  stated screen.
* Good, because one rule set alone draws the warning far later above 60 frames per second: at 120 the
  second estimate is 0.7 to 0.8 GB lower at 1920 by 1080 by default.
* Good, because the pass that uses spare memory starts from twice the second estimate. Under all six
  rule sets at 1920 by 1080 and up to 60 frames per second it now takes 12.0 GB of available memory in
  place of 12.8 on four threads, and 16.8 in place of 17.6 on 24, so 16 GiB of available memory are
  enough again.
* Bad, because some estimates rise. The table shows the main cases in bytes per pixel, with flash maps.
  100 bytes per pixel are 0.21 GB at 1920 by 1080 and 0.83 GB at 3840 by 2160.
* Bad, because without flash maps an estimate falls less or rises more, by 10 bytes per pixel for one
  rule set and 40 for all six. A run without them is refused below 9.5 GB at 3840 by 2160 under
  all six rule sets, where it was refused below 9.3.
* Bad, because for a range of distances the first estimate for the Trace proposal alone stays below the
  peak of real video that flashes. The stroboscope of ADR 0574 held 361 bytes per pixel, where it
  counts 325. The second counts 1,075, so between the two the analysis starts with the warning.
* Neutral, because neither estimate counts the pictures for the HTML report that wait in memory when the
  disk is full
  ([ADR 0605](0605-the-pictures-of-the-report-leave-a-full-disk.md)). Then a run can need more than both.

| Estimate | Rule sets | Viewing condition | Frames per second | Before | Now |
| --- | --- | --- | ---: | ---: | ---: |
| first | WCAG 2.3.1 | default | up to 60 | 165 | 170 |
| first | Trace proposal | default | up to 60 | 80 | 100 |
| first | Trace proposal | stated | up to 60 | 110 | 190 |
| first | Trace proposal | range | up to 60 | 155 | 325 |
| first | all six | stated | up to 60 | 1,285 | 1,340 |
| first | all six | range | up to 60 | 1,530 | 1,705 |
| second | ISO 9241-391 | default | up to 60 | 520 | 540 |
| second | NHK/JBA | default | up to 60 | 530 | 545 |
| second | Trace proposal | default | up to 60 | 190 | 225 |
| second | Trace proposal | stated | up to 60 | 440 | 565 |
| second | Trace proposal | range | up to 60 | 815 | 1,075 |
| second | all six | range | up to 60 | 2,995 | 3,020 |
| second | all six | default | 120 | 2,265 | 2,260 |
| second | all six | default | 240 | 3,465 | 3,820 |
| second | all six | stated | 120 | 2,750 | 2,830 |
| second | all six | range | 120 | 3,595 | 3,800 |

### Confirmation

The unit tests of `crates/seizurecheck-cli/src/memory.rs` and `run.rs` hold the figures, and
`each_estimate_is_a_tenth_above_the_highest_peak_measured` and
`the_estimates_of_the_trace_proposal_cover_its_peaks_on_a_stated_screen` hold them to the peaks below.
`an_analysis_that_may_run_short_of_memory_warns_and_gets_its_verdict` in
`crates/seizurecheck-cli/tests/cli.rs` holds the warning.

## Pros and Cons of the Options

### A figure falls only when a change removed its memory, and the peak is the highest from one to 24 threads

The reason for a lower figure is a change of the program that can be named.

* Good, because a lucky run or a clip left out can't lower an estimate.
* Bad, because a figure that was too high from the start stays too high.
* Bad, because a peak on 24 threads needs a machine with as many. On a smaller one the figures can't be
  checked in full.

### Every figure follows the latest peaks

Each new measurement sets all figures again.

* Good, because the figures are as close as they can be.
* Bad, because the peaks of one clip differ between runs by up to 4% for one rule set and once by 12%,
  and a figure would move with them.

### A figure never falls

The rule of ADR 0572 as it was.

* Good, because an estimate once shown to be enough stays enough.
* Bad, because the warning stays where the analysis fits, and work on memory never reaches the user.

## More Information

This record narrows ADR 0534, ADR 0572, ADR 0574,
[ADR 0575](0575-each-rule-set-alone-stays-below-the-second-estimate-at-240-frames-per-second.md) and
[ADR 0591](0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md).

Peaks of the glibc release build on 25 December 2026, `--no-html --json`, in one pass, on a machine
shared with other work. Bytes per pixel are (peak less 160 MB) divided by the pixels of a frame, flash maps
included. The clips are those of ADR 0572, the stripes those in 10 bits. Two states of the program were
measured, and the higher peak counts: the changes of issues
[54](https://github.com/martinfrancois/seizurecheck/issues/54),
[824](https://github.com/martinfrancois/seizurecheck/issues/824),
[825](https://github.com/martinfrancois/seizurecheck/issues/825) and
[882](https://github.com/martinfrancois/seizurecheck/issues/882) on ADR 0642, and the same with the
other changes for version 0.7.0. The largest peaks were measured on both and differed by at most 2% for all
six rule sets and by at most 5% for one, no more than two runs of the same state.

All six rule sets, on 24 threads if the table says nothing else. The clips after the stripes were not run
on fewer:

| Clip | Peak | Bytes per pixel |
| --- | ---: | ---: |
| stripes, 1920 by 1080, 60 per second | 2,811 MiB | 1,344 |
| the same on 4 threads | 2,761 MiB | 1,319 |
| stripes, 1280 by 720, 60 per second, 1 thread | 1,266 MiB | 1,266 |
| the same on 4 threads | 1,299 MiB | 1,305 |
| the same on 8 threads | 1,316 MiB | 1,323 |
| the same on 16 threads | 1,331 MiB | 1,341 |
| the same on 24 threads, the highest of five runs | 1,327 MiB | 1,337 |
| the same without flash maps | 1,321 MiB | 1,329 |
| the same with an HTML report | 1,326 MiB | 1,335 |
| stripes, 1280 by 720, 120 per second | 1,936 MiB | 2,029 |
| stripes, 1280 by 720, 240 per second | 2,308 MiB | 2,453 |
| stripes, 1280 by 720, 300 per second | 2,760 MiB | 2,967 |
| meadow, 1920 by 1080, 60 per second | 2,188 MiB | 1,029 |
| red flicker, 1920 by 1080, 30 per second | 1,995 MiB | 932 |
| fast cuts, 1920 by 1080, 30 per second | 1,923 MiB | 895 |
| flashing video, 1920 by 1080, 24 per second | 1,510 MiB | 686 |

The 2,029 bytes at 120 frames per second were measured on 16 threads, on 24 it was 2,028.

One rule set alone at 1920 by 1080, bytes per pixel, the highest of all runs. The first three columns are
the stripes at 60 frames per second. The three real clips were run on 24 threads, and under the Trace
proposal and WCAG 2.3.1 the meadow on one and four as well:

| Rule set | 1 thread | 4 threads | 24 threads | Stripes, 120 per second | Stripes, 240 per second | Meadow | Fast cuts | Flashing video |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ITU-R BT.1702-3 | 406 | 417 | 430 | 552 | 769 | 288 | 251 | 194 |
| Ofcom | 434 | 444 | 461 | 579 | 789 | 312 | 234 | 193 |
| WCAG 2.3.1 | 244 | 255 | 256 | 330 | 476 | 153 | 126 | 101 |
| ISO 9241-391 | 445 | 465 | 487 | 661 | 697 | 343 | 246 | 207 |
| Trace proposal | 193 | 201 | 175 | 231 | 294 | 73 | 50 | 58 |
| NHK/JBA | 454 | 467 | 495 | 605 | 814 | 333 | 300 | 224 |

The gradual red flicker of ADR 0575 at 240 frames per second held 322 bytes per pixel under the Trace
proposal.

On the stated screen of ADR 0574 and for its range of distances, stripes at 60 frames per second, bytes
per pixel with the second estimate beside them:

| Rule sets | Size | Stated | Second estimate | Range | Second estimate |
| --- | --- | ---: | ---: | ---: | ---: |
| WCAG 2.3.1 | 1920 by 1080 | 178 | 515 | 383 | 975 |
| Trace proposal | 1920 by 1080 | 469 | 565 | 843 | 1,075 |
| both | 1920 by 1080 | 614 | 1,030 | 1,138 | 2,000 |
| all six | 1280 by 720 | 1,612 | 2,050 | 2,198 | 3,020 |

In ordinary video the fast cuts held 142 bytes per pixel under the Trace proposal on the stated screen and
287 for the range, where the first estimate counts 190 and 325, and 126 and 201 under WCAG 2.3.1, where it
counts 285 and 515. The stroboscope held 174 and 361 under the Trace proposal, 141 and 240 under WCAG
2.3.1.

At 3840 by 2160 under the Trace proposal the animated PNG peaked at 1,497 MiB, 170 bytes per pixel, on
one thread. At 7680 by 4320 it peaked at 4,782 MiB, 146 bytes per pixel, on
one thread, and an HEVC clip at 4,492 MiB, 137, on 24. The second estimate counts 225. The clip of 3840
by 2160 pixels in ADR 0572 was not measured again with glibc. The figure with musl is below.

### Whether the parallel pass fits in the memory it asks for

ADR 0572 gives 11.8 GB at 1920 by 1080 and 46.1 GB at 3840 by 2160 for the parallel pass under all six
rule sets on four threads. It is now 12.0 and 47.2 GB with a report, and longer queues take another 0.7
and 2.8 GB. As there, clips of 640 by 360 pixels ran at the least memory that starts the parallel pass
and at the least that starts the longer queues, with the limits of the figures before this record: the
flashing video in 8 and in 10 bits, the meadow clip and the stripes, the last three in 10-bit 4:4:4. Up
to 24 threads the flashing video in 8 bits held the most. Bytes per pixel without the fixed part:

| Threads | Held at the limit | Asked for now | Held with the longer queues | Asked for now |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 2,352 | 5,648 | 2,723 | 5,984 |
| 8 | 2,453 | 6,800 | 2,869 | 7,136 |
| 12 | 2,926 | 7,952 | 3,282 | 8,288 |
| 24 | 3,089 | 7,952 | 3,410 | 8,288 |

An HTML report changed the peak at the limit by at most 4%.

Larger pictures hold up to 12% more bytes per pixel. On four threads the flashing video held:

| Size | At the limit | Bytes per pixel | With the longer queues | Bytes per pixel |
| --- | ---: | ---: | ---: | ---: |
| 640 by 360 | 669 MiB | 2,352 | 751 MiB | 2,723 |
| 1280 by 720 | 2,444 MiB | 2,607 | 2,837 MiB | 3,054 |
| 1920 by 1080 | 5,129 MiB | 2,516 | 5,928 MiB | 2,920 |

So at 1920 by 1080 the parallel pass peaked at 5.4 GB and with the longer queues at 6.3 GB, about half of
the 12.0 and 12.7 GB it asks for. ADR 0572 measured 8.0 GB. The parallel pass has not been run at 3840 by
2160.

### The Linux programs of a release stay below their estimates

The Linux programs of a release are built for musl
([ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md)), and the settings
of the allocator in ADR 0642 work only with glibc. All figures above come from glibc builds. So the clips
with the highest peaks ran again on the same day with the musl program that `cargo xtask dist` made from
the code of version 0.7.0, in 73 runs. None of the 63 in one pass went over its second estimate, and no
typical video went over the first. The 10 in the parallel pass held at most 39% of the bytes per pixel it
asks for. The figures stay. The highest peaks of the stripes in one pass at up to 60 frames per second, bytes per
pixel with flash maps:

| Rule sets | musl | glibc | Second estimate |
| --- | ---: | ---: | ---: |
| ITU-R BT.1702-3 | 414 | 430 | 475 |
| Ofcom | 441 | 461 | 510 |
| WCAG 2.3.1 | 246 | 256 | 285 |
| ISO 9241-391 | 452 | 487 | 540 |
| Trace proposal | 195 | 201 | 225 |
| NHK/JBA | 461 | 495 | 545 |
| all six | 1,303 | 1,344 | 1,480 |

At 120 frames per second they held at most 86% of the second estimate, and on the stated screen or for its
range of distances at most 80%. The forest clip of 3840 by 2160 pixels peaked at 7,768 MiB under all six
rule sets, 963 bytes per pixel, where the first estimate counts 1,135. The parallel pass at 1920 by 1080 on
four threads peaked at 4,164 MiB, and with the longer queues at 4,882 MiB.

Three cases held clearly more than with glibc: the stripes under the Trace proposal on 24 threads, 195 for
175, and at 120 frames per second, 262 for 231, and WCAG 2.3.1 on the stated screen, 193 for 178. With musl,
240 and 300 frames per second, 7680 by 4320 and the stroboscope were not run. The programs for macOS and
Windows were not measured.
