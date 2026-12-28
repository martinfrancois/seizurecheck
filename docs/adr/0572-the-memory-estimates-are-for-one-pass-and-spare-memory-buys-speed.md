---
status: accepted
date: 2026-12-24
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The memory estimates are for one pass, and spare memory buys speed

Narrowed by [ADR 0522](0522-the-memory-limit-is-stated-in-mb-or-gb.md): the limit is stated as
`--memory 4GB`, with its unit, in place of `--memory-mb 4000`.

Narrowed by [ADR 0591](0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md): a
run that writes a report also keeps flash maps, which add 15 bytes per pixel for each rule set and at
most 60. The figures below do not count them: the peaks were measured before there were flash maps.

Narrowed by [ADR 0534](0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md):
the count of a failure past the limit raised both estimates, and the second has a frame-rate term of
its own.

Narrowed by [ADR 0574](0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md): on a
stated screen the estimates count a rule set once for each 10 degree field it measures.

Narrowed by [ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md): the parallel
pass also asks for the pictures that the decoder threads of a ProRes file hold.

Narrowed by [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md):
a figure falls when a change removed the memory it was measured for, peaks are taken on up to 24 threads,
and every figure is measured again.

Narrowed by [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md):
a small parallel pass runs with little more memory than the second estimate, below the limit given here
for the full one.

Narrowed by [ADR 0652](0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md): a warning can
also come while the analysis runs, when two frames are so close that ISO 9241-391 needs a count of its own.

## Context and Problem Statement

ADR 0337 takes its two estimates from peaks measured on 7 December 2026, 10% higher. Since
10 December the command has two ways to analyse a file. With much spare memory and at least four
threads it checks patterns in a parallel pass, which keeps more frames so that more threads have
work. Without that, it analyses in one pass. ADR 0337 does not mention the parallel pass.

Before the release of 0.5.0 the peaks were measured again
([issue 926, the estimates leave out the parallel pass](https://github.com/martinfrancois/seizurecheck/issues/926)).
A flashing video of 1920 by 1080 pixels peaked at 7,671 MiB under all six rule sets on a machine
with spare memory, while the second estimate was 3.1 GB. The same file took 1,807 MiB with
`--memory-mb 3200`. In one pass, two of the clips went over an estimate,
by 1% to 13%.

Which of the two ways do the estimates describe, and what are their figures?

## Decision Drivers

* A file that the machine can analyse must not be refused.
* No real clip measured goes over the second estimate, because above it there is no warning.
* A user can tell from the docs how much memory a file needs, and why the command takes more on a
  larger machine.

## Considered Options

* Estimates for one pass, with the figures raised to the new peaks
* Estimates for the parallel pass
* A lower limit on the memory of the parallel pass

## Decision Outcome

Chosen option: "Estimates for one pass, with the figures raised to the new peaks", because one pass
is what an analysis needs. The parallel pass starts only when the memory the analysis may take is at
least twice the second estimate and the frames it queues. At that limit it held at most 54% of
what it asks for per pixel, on clips of 640 by 360 pixels, and the highest peak at 1920 by 1080 was
68% of the limit ([below](#more-information)). So the limit stays.

Each figure is the highest peak measured in one pass, 10% higher and rounded up to 5 bytes per
pixel. A figure of ADR 0337 that is already higher stays. This changes five figures:

| Figure in `memory.rs`, bytes per pixel | Before | Now |
| --- | ---: | ---: |
| first estimate, ISO 9241-391 | 240 | 300 |
| first estimate, Trace proposal | 5 | 15 |
| first estimate, the most for all rule sets | 950 | 1,065 |
| second estimate, ITU-R BT.1702-3 | 370 | 420 |
| second estimate, WCAG 2.3.1 | 175 | 230 |

The 160 MB, the 50 bytes that every rule set shares, the most of the second estimate, 1,415, and the
4 bytes for each frame per second above 60 stay.

What follows under all six rule sets at up to 60 frames per second:

| Picture | First estimate | Second estimate | 8 GB machine | 16 GB machine |
| --- | ---: | ---: | --- | --- |
| 1920 by 1080 | 2.4 GB | 3.1 GB | starts, with no warning when 3.1 GB are available | the same, and the parallel pass from about 11.8 GB available on four threads |
| 3840 by 2160 | 9.0 GB | 11.9 GB | refused | starts when 9.0 GB are available, with a warning below 11.9 GB |

One rule set alone needs at most 4.6 GB at 3840 by 2160 by the second estimate, so it can run on
8 GB.

### Consequences

* Good, because each peak measured again in one pass lies below the first estimate for ordinary
  video and below the second for all video.
* Good, because a machine of 8 GB still analyses 1920 by 1080 under all six rule sets.
* Bad, because a 3840 by 2160 file under all six rule sets is now refused with 8.0 to 9.0 GB
  available, where it started with a warning before. `--memory-mb` still starts it.
* Bad, because two checks that start side by side both count the same spare memory, and can both
  take the parallel pass. The docs tell a user to give each its share with `--memory-mb`.
* Neutral, because the parallel pass needs a little more available memory under ITU-R BT.1702-3
  alone, as it starts from twice the second estimate. The longer decoder queue under WCAG 2.3.1
  alone starts later for the same reason.
* Neutral, because the complete check counts 9,600 MB for the real footage in place of 8,600, and
  the macOS runner states 10,000 MB for its two 4K clips.
* Neutral, because the cases of issues
  [824](https://github.com/martinfrancois/seizurecheck/issues/824) (an animated image on one
  thread), [825](https://github.com/martinfrancois/seizurecheck/issues/825) (a stated viewing
  condition) and [882](https://github.com/martinfrancois/seizurecheck/issues/882) (ISO 9241-391 at
  240 frames per second) can still go over the second estimate.

### Confirmation

The unit tests of `crates/seizurecheck-cli/src/memory.rs`, and in `run.rs` the tests
`one_standard_uses_pattern_bounds_only_when_their_memory_fits` and
`cli_parallel_schedule_allocates_workers_queues_and_replay_window_for_1080p`. A change that moves the
memory of an analysis measures the clips below again, each with a `--memory-mb` below the start of
the parallel pass and once without.

## Pros and Cons of the Options

### Estimates for one pass, with the figures raised to the new peaks

The estimates answer whether the machine can analyse the file at all.

* Good, because the refusal and the warning come only where they are needed.
* Bad, because the peak a user sees on a large machine is higher than both estimates.

### Estimates for the parallel pass

The second estimate rises above the 3,802 bytes per pixel measured there.

* Good, because no peak goes over an estimate.
* Bad, because a 1920 by 1080 file would warn below 8 GB available, though 2 GB hold it.

### A lower limit on the memory of the parallel pass

The parallel pass queues fewer frames.

* Good, because the peak on a large machine falls.
* Bad, because the queued frames keep the threads busy, and what a lower limit costs in time has not
  been measured. Holding less memory without losing speed is the work of
  [issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) and
  [issue 573](https://github.com/martinfrancois/seizurecheck/issues/573).

## More Information

This record narrows
[ADR 0316](0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md), whose memory
counted for the footage it raises,
[ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md),
whose figures of 7 December 2026 it replaces, and
[ADR 0380](0380-the-macos-footage-check-sets-the-memory-budget-for-two-4k-files.md), whose budget
of 9000 MB it raises.

Peaks of a release build of 24 December 2026, made during the work on version 0.5.0, `--threads 4 --no-html
--json`, 1920 by 1080, on a machine shared with other work. Bytes per pixel are (peak less 160 MB) divided by
the pixels of a frame. One pass is a run with `--memory-mb` between 1300 and 3700 at that size, "spare memory" a
run without it. The clips and the stripes are those of ADR 0337. The flashing video is a real file of 34 seconds
and 24 frames per second that can't be shared.

All six rule sets:

| Clip | One pass | Bytes per pixel | Spare memory | Bytes per pixel |
| --- | ---: | ---: | ---: | ---: |
| meadow, 60 per second | 2,052 MiB | 961 | 2,486 MiB | 1,180 |
| meadow, 60 per second, 8 threads | 2,063 MiB | 966 | | |
| fast cuts, 30 per second | 1,855 MiB | 861 | 2,699 MiB | 1,288 |
| flashing video, 24 per second | 1,807 MiB | 837 | 7,671 MiB | 3,802 |
| stripes, 8-bit, 30 per second | 2,396 MiB | 1,135 | 3,533 MiB | 1,710 |
| stripes, 10-bit, 30 per second | 2,509 MiB | 1,191 | 3,686 MiB | 1,787 |
| stripes, 10-bit, 60 per second | 2,690 MiB | 1,283 | 4,812 MiB | 2,356 |
| stripes, 10-bit, 120 per second | 3,103 MiB | 1,492 | 4,269 MiB | 2,082 |
| stripes, 10-bit, 240 per second | 3,594 MiB | 1,740 | 5,770 MiB | 2,841 |

An HTML report changed these one-pass peaks by less than 1%: 962, 833 and 1,277 bytes per pixel for
the meadow clip, the flashing video and the stripes at 60 per second.

The forest clip of 3840 by 2160 pixels at 60 frames per second peaked at 7,594 MiB in one pass under
all six rule sets with `--memory-mb 9500`, 941 bytes per pixel, where it held 853 on 3 December. The
first estimate for it, 9.0 GB, is 13% above that peak. The clip of 4096 by 2160, the stripes
of 3840 by 2160 and the stripes of 8 seconds were not measured again.

One rule set alone in one pass, bytes per pixel:

| Rule set | Meadow | Flashing video | Stripes, 10-bit, 60 per second |
| --- | ---: | ---: | ---: |
| ITU-R BT.1702-3 | 262 | 217 | 425 |
| Ofcom | 286 | 213 | 446 |
| WCAG 2.3.1 | 120 | 130 | 254 |
| ISO 9241-391 | 316 | 234 | 434 |
| Trace proposal | 56 | 42 | 111 |
| NHK/JBA | 309 | 246 | 446 |

With spare memory, one rule set alone took 235 to 813 bytes per pixel on the meadow clip and 107 to
1,398 on the stripes. The available memory from which the parallel pass starts is computed in
`analyzer_for_with` of `crates/seizurecheck-cli/src/run.rs`.

### Whether the parallel pass fits in the memory it asks for

Under all six rule sets on four threads the parallel pass asks for 11.8 GB at 1920 by 1080 and
46.1 GB at 3840 by 2160. With another 2.9 and 11.5 GB it also uses longer queues. The highest peak
at 1920 by 1080, 7,671 MiB or 8.0 GB, leaves 3.7 GB of the 11.8. How much memory was available in
that run was not recorded, so it may have used the longer queues and asked for 14.6 GB.

To test the limit itself, five clips of 640 by 360 pixels ran with `--memory-mb` at the least
memory that starts the parallel pass, and at the least that starts the longer queues, on 4, 8, 12
and 24 threads: the flashing video in 8 and in 10 bits, the meadow clip, the flashing stripes and
slowly moving bars, the last four in 10-bit 4:4:4. Small pictures make that cheap, and the peak
grows with the pixels: the flashing video in 8 bits held 3,635 bytes per pixel at this size with the
longer queues, and 3,802 at 1920 by 1080. The table gives the clip that held the most, always the
flashing video in 8 bits, in bytes per pixel without the fixed part:

| Threads | Held at the limit | Asked for | Held with the longer queues | Asked for |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 2,960 | 5,518 | 3,635 | 6,910 |
| 8 | 3,221 | 6,670 | 3,714 | 8,062 |
| 12 | 3,756 | 7,822 | 4,529 | 9,214 |
| 24 | 4,149 | 7,822 | 4,707 | 9,214 |

An HTML report changed the peak at the limit by less than 3%. With more memory than the limit, the
pictures for the report may take what is left, up to 4.3 GB. That was not measured. ITU-R BT.1702-3, Ofcom, ISO 9241-391
and NHK/JBA alone held at most 674 bytes per pixel at the limit, of at least 1,672 asked for
in the build measured. By the figures of both sizes, an analysis of 3840 by 2160 in the parallel
pass on four threads would hold about 25 to 32 GB of the 46.1 it asks for. That size has not been
run.
