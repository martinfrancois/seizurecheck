---
status: accepted
date: 2026-12-24
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Each rule set alone stays below the second estimate at 240 frames per second

Narrowed by [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md):
each frame per second above 60 adds 4 bytes per pixel and rule set to the second estimate, at most 13, in
place of 10 for any selection.

## Context and Problem Statement

Each frame per second above 60 adds 10 bytes per pixel to the second memory estimate and 4 to the
first ([ADR 0534](0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md)). The 10
come from all six rule sets together, and one rule set alone was not measured above 60.
[Issue 882, the memory warning underestimates ISO 9241-391 on red flicker at 240 frames per second](https://github.com/martinfrancois/seizurecheck/issues/882)
measured peaks of up to 3.35 GB at 1920 by 1080, where the second estimate was 2.67 GB. Those runs
used the `dev` profile and set no memory limit, so the command could take the parallel pass, which
the estimates leave out.

Do the estimates cover an analysis in one pass at 240 frames per second?

## Decision Drivers

* No real clip measured goes over the second estimate, because above it there is no warning.
* A file that the machine can analyse must not be refused.

## Considered Options

* Keep the 10 bytes, and hold the estimates to the peaks in a test
* Fewer bytes for each frame per second
* A figure of its own for each rule set

## Decision Outcome

Chosen option: "Keep the 10 bytes, and hold the estimates to the peaks in a test", because every peak
in one pass lies below the second estimate, and between 60 and 120 frames per second the stripes of
ADR 0534 need all 10 of them.

Peaks of the release build in one pass on 24 December 2026 at 1920 by 1080 and 240 frames per second,
`--threads 4 --memory 2700MB --no-html --json`, in bytes per pixel above the 160 MB that every analysis
holds, flash maps included. One run each, on a machine shared with other work, on the code of version
0.6.0 with the changes of issues [54](https://github.com/martinfrancois/seizurecheck/issues/54),
[824](https://github.com/martinfrancois/seizurecheck/issues/824) and
[825](https://github.com/martinfrancois/seizurecheck/issues/825), before
[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md).
The red flicker is the
clip of the issue, 2.5 seconds. In the gradual one the red comes and goes in three steps each. The
stripes are the 10-bit ones of
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md).

| Rule set | Red flicker | Gradual red flicker | Stripes | Second estimate |
| --- | ---: | ---: | ---: | ---: |
| ISO 9241-391 | 486 | 615 | 697 | 2,320 |
| ITU-R BT.1702-3 | 513 | 435 | 763 | 2,285 |
| Ofcom | 540 | 489 | 795 | 2,340 |
| NHK/JBA | 561 | 488 | 812 | 2,330 |
| WCAG 2.3.1 | 377 | 338 | 479 | 2,100 |
| Trace proposal | 211 | 309 | 246 | 1,990 |

All six rule sets were measured on the same stripes at 1280 by 720. They took 2,412 bytes per pixel,
where the second estimate counts 3,465.

### Consequences

* Good, because the warning comes before an analysis in one pass can run short on these clips.
* Bad, because at 240 frames per second one rule set alone took at most 35% of its second estimate, so
  the warning also comes where the memory is enough.
* Bad, because no ordinary video above 60 frames per second was measured, so nothing shows how close
  the first estimate is there.

### Confirmation

`the_second_estimate_covers_the_peaks_measured_at_240_frames_per_second` in
`crates/seizurecheck-cli/src/memory.rs` holds the second estimate to the highest peak of each rule set,
and `each_frame_per_second_above_60_adds_4_bytes_per_pixel_and_4_to_13_in_flashing_video` there holds the
bytes for each frame per second.

## Pros and Cons of the Options

### Keep the 10 bytes, and hold the estimates to the peaks in a test

The option chosen, described above.

* Good, because nothing changes for a user.

### Fewer bytes for each frame per second

Lower the 10 to what the highest peak at 240 frames per second needs.

* Good, because fewer files at high frame rates would draw the warning.
* Bad, because the memory of stripes grows fastest between 60 and 120 frames per second, and there the
  estimate would grow by less.

### A figure of its own for each rule set

Give each rule set the bytes that it adds itself for each frame per second above 60.

* Good, because the estimate for one rule set would be closer to its peak.
* Bad, because it adds six figures, and each change of the analysis has to measure them again.
