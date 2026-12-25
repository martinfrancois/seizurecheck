---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The estimate for flashing video has a frame-rate term of its own

Narrowed by [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md):
every figure is measured again, and the second estimate adds 4 bytes per pixel and rule set, at most 13,
for each frame per second above 60.

## Context and Problem Statement

[ADR 0532](0532-a-failure-reports-its-highest-count.md) counts the transitions of a failure past the
limit. While a pixel is near the limit or over it, the count keeps bits for each frame of the last
second. So flashing video holds more memory than before, and more with each frame per second. Stripes
that flash over the whole frame went over the second estimate of
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md): 1,506 bytes per
pixel at 60 frames per second, where it counted 1,475 with the flash maps.

Both estimates added the same 4 bytes per pixel for each frame per second above 60. Which figures
hold now?

## Decision Drivers

* No clip measured goes over the second estimate, because above it there is no warning.
* A file of ordinary video is not refused for memory that only flashing video takes.

## Considered Options

* A frame-rate term for each estimate
* A larger frame-rate term for both estimates
* Keep the starts of runs in one place instead of two

## Decision Outcome

Chosen option: "A frame-rate term for each estimate", because only the second estimate describes the
video that needs the bits. The first keeps 4 bytes per pixel for each frame per second above 60, and
the second takes 10. That is the 9.9 bytes that the stripes of 1280 by 720 pixels held more for each
frame per second between 60 and 120, rounded up. The smallest stripes, 960 by 540, held 11.5 more, but
they stay below the estimate, by 3% at 120 frames per second and by 15% at 240.

The other figures follow the rule of ADR 0572: the highest peak measured, 10% higher and rounded up to
5 bytes per pixel, and a figure that is already higher stays. The flash maps are in the peaks, so
their 15 bytes per rule set and 60 for all are taken off after the 10%.

| Figure in `memory.rs`, bytes per pixel | Before | Now |
| --- | ---: | ---: |
| first estimate, ITU-R BT.1702-3 | 240 | 255 |
| first estimate, Ofcom | 265 | 280 |
| first estimate, ISO 9241-391 | 300 | 315 |
| first estimate, the most for all rule sets | 1,065 | 1,095 |
| second estimate, WCAG 2.3.1 | 230 | 235 |
| second estimate, ISO 9241-391 | 440 | 455 |
| second estimate, Trace proposal | 115 | 125 |
| second estimate, NHK/JBA | 450 | 465 |
| second estimate, the most for all rule sets | 1,415 | 1,605 |
| second estimate, each frame per second above 60 | 4 | 10 |

Under all six rule sets, at up to 60 frames per second and with a report, that is 2.6 and 3.7 GB at
1920 by 1080 and 9.8 and 14.0 GB at 3840 by 2160.

The figures that count the estimate of a file follow. The complete check counts 10,400 MB for the real
footage, and the macOS runner states 11 GB for its two 4K clips. The 9,600 MB and 10 GB before were
from before the flash maps: with them, the clip of 4096 by 2160 pixels already needed 10,113 MB.

### Consequences

* Good, because each peak measured lies below its estimate.
* Good, because the first estimate, which refuses a file, grows by 3% for all six rule sets and not with the frame rate.
* Bad, because more files draw the warning. At 120 frames per second under all six rule sets the
  second estimate is 1.1 GB higher than before at 1920 by 1080 and 4.6 GB higher at 3840 by 2160.
* Bad, because the parallel pass starts from twice the second estimate. Under all six rule sets at
  1920 by 1080 on four threads it takes 12.8 GB of available memory instead of 12.0, and at 120 frames
  per second 15.3 GB instead of 13.0. On 24 threads it takes 17.6 GB instead of 16.8, so 16 GiB of
  available memory are no longer enough.
* Bad, because one rule set alone was not measured above 60 frames per second. The 10 bytes come from
  all six together, so the second estimate is probably too high there.

### Confirmation

The unit tests of `crates/seizurecheck-cli/src/memory.rs`, and in `run.rs` the tests
`one_standard_uses_pattern_bounds_only_when_the_full_reserve_fits` and
`cli_parallel_schedule_allocates_workers_queues_and_replay_window_for_1080p`.

## Pros and Cons of the Options

### A frame-rate term for each estimate

The first estimate adds 4 bytes and the second 10.

* Good, because each estimate describes the video it is for.
* Bad, because there is one more figure to measure.

### A larger frame-rate term for both estimates

Both add 10 bytes.

* Good, because there is one figure.
* Bad, because ordinary video at 120 frames per second and 3840 by 2160 pixels would be refused with
  3 GB more available than it needs.

### Keep the starts of runs in one place instead of two

The count above the limit keeps the starts it counts, and the counter keeps the starts its rings
drop. While the count runs, both hold them.

* Good, because flashing video would hold about half as much more, by estimate and not by measurement.
* Bad, because the count begins and ends with the flashing, and the counter has to have the starts of
  the last second whenever it begins again.

## More Information

This record narrows
[ADR 0316](0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md),
[ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md),
[ADR 0380](0380-the-macos-footage-check-sets-the-memory-budget-for-two-4k-files.md) and ADR 0572.

Peaks of the release build on 24 December 2026, `--threads 4 --no-html --json`, in one pass, on a
machine shared with other work. "Before" is the commit below the flash changes of 0.6.0, "now" the
last of them. Bytes per pixel are (peak less 160 MB) divided by the pixels of a frame, flash maps
included. The clips are those of ADR 0337, and the same stripes in smaller pictures.

All six rule sets:

| Clip | Before | Bytes per pixel | Now | Bytes per pixel |
| --- | ---: | ---: | ---: | ---: |
| stripes, 1920 by 1080, 60 per second | 2,655 MiB | 1,266 | 3,132 MiB | 1,506 |
| stripes, 1280 by 720, 60 per second | 1,259 MiB | 1,259 | 1,482 MiB | 1,512 |
| stripes, 1280 by 720, 120 per second | 1,532 MiB | 1,569 | 2,002 MiB | 2,104 |
| stripes, 1280 by 720, 240 per second | 1,931 MiB | 2,024 | 2,478 MiB | 2,646 |
| stripes, 960 by 540, 60 per second | 771 MiB | 1,250 | 898 MiB | 1,508 |
| stripes, 960 by 540, 120 per second | 980 MiB | 1,673 | 1,240 MiB | 2,200 |
| stripes, 960 by 540, 240 per second | 1,296 MiB | 2,313 | 1,609 MiB | 2,945 |
| meadow, 1920 by 1080, 60 per second | 2,163 MiB | 1,016 | 2,225 MiB | 1,048 |
| fast cuts, 1920 by 1080, 30 per second | 1,917 MiB | 892 | 1,930 MiB | 899 |

At 240 frames per second the smallest stripes were over the second estimate before these changes too:
2,313 bytes per pixel of 2,195. With the figures above it counts 2,265 at 120 frames per second and
3,465 at 240.

One rule set alone at 1920 by 1080 and 60 frames per second, bytes per pixel:

| Rule set | Meadow before | Meadow now | Stripes before | Stripes now |
| --- | ---: | ---: | ---: | ---: |
| ITU-R BT.1702-3 | 281 | 289 | 387 | 437 |
| Ofcom | 306 | 313 | 412 | 459 |
| WCAG 2.3.1 | 133 | 145 | 216 | 269 |
| ISO 9241-391 | 335 | 345 | 404 | 472 |
| Trace proposal | 62 | 64 | 116 | 172 |
| NHK/JBA | 330 | 333 | 414 | 480 |

Not measured again: the stripes of 1920 by 1080 pixels at 120 and 240 frames per second, the clips of
3840 by 2160 and 4096 by 2160 pixels, the parallel pass, and the
flashing video of ADR 0572. Look at this decision again when one of them goes over its estimate.
