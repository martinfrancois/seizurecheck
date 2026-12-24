---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A 3840 by 2160 analysis under the pattern rule sets stays above 1 GB

Narrowed by [ADR 0323](0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md): a change for
memory may make the analysis up to about 1% slower, by martinfrancois's decision of 2026-12-01, and
the code values of 8-bit video are kept in 8 bits, 3 bytes per pixel less for each frame kept.

Narrowed by [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md):
the four rule sets with a pattern rule also count flash transitions between turning points, which
adds 81 bytes per pixel, and the two tests of this record now peak at 1.78 and 2.01 GB, above the
1.8 GB limit of the test analyses for the second, which runs alone.

Narrowed by [ADR 0326](0326-the-frame-map-is-built-one-direction-at-a-time.md): the frame map is
built one direction at a time: the chains of one direction and what each pixel keeps of the
others take 10 bytes per pixel in place of the 24 of four directions.

Narrowed by [ADR 0571](0571-what-the-flash-stages-still-hold-per-pixel.md): of the two
tests of this record, `uhd-period-6` now peaks below 1 GB. `uhd-period-8` does so without NHK/JBA and
stays 2% above with it. That record lists what the flash stages still hold.

## Context and Problem Statement

The pattern tests `uhd-period-6` and `uhd-period-8` analyse 16 still frames of 3840 by 2160 pixels,
8,294,400 pixels each, under ITU-R BT.1702-3, Ofcom, the provisional ISO 9241-391 and NHK/JBA. Each peaked at
1.66 and 1.89 GB on `main` at e5e5ab2e
([issue 54](https://github.com/martinfrancois/seizurecheck/issues/54)). The issue asks that the flash
stages hold less per pixel and that both tests stay under 1 GB, or that a record says why they
cannot. A change may only hold the same values in less memory: no threshold, frame or analysis
version may change, and the pinned digests must stay as they are.

Four changes do that, and the tests now peak at 1.25 and 1.48 GB:

* The two pattern detectors of these rule sets share the chains of the frame they scan, the
  returned flags and the plane a motion window writes its new tracks into. Each detector scans,
  builds its frame map and moves its window before the next one starts. Each sets every pixel of
  those planes from its own state before it reads them; where a pixel's new track is the default
  and the plane already holds the default, it leaves that value in place, which is the same.
* A pixel's track in the motion window keeps its way in the top bit of its step's frame, so a
  track takes 8 bytes, not 12. A frame number stops at 2^30 - 1, so that bit is always free.
  The two changes save 8 bytes per pixel with one detector and 41 more for each detector after
  the first, 49 with two.
* WCAG's adjacent extrema read the luminance of the frame before from the photometry history,
  which keeps that frame for every lookback, in place of a copy of their own. 8 bytes per pixel
  go under WCAG.
* A leg of WCAG's single-channel reading of gradual red keeps its two flags in one byte. 4 bytes
  per pixel go under WCAG.

What is left of 1.48 GB, and can the rest go the same way?

## Decision Drivers

* Every report stays the same byte for byte, on any number of threads.
* No unsafe code in the core ([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)).
* A change for memory is kept only when a measurement shows the gain, and it must not make the
  analysis slower.

## Considered Options

* Keep the four changes and record what is left
* Build the frame map one direction at a time
* Store frame numbers in 16 bits
* Keep 8-bit code values in 8 bits

## Decision Outcome

Chosen option: "Keep the four changes and record what is left", because each of the other three
changes how a stage computes, not only how it stores, and each needs a measurement of time of its
own. 1 GB at 3840 by 2160 is 120 bytes per pixel. The process of these tests peaks at 179 bytes
per pixel, and the analysis allocates about 174: the 170 of the table below, about 3 for the
edge lists of the plateau stages and less than 1 for the planes of each tile.

What an analysis of these tests holds per pixel, counted from the code and checked against the
allocations of `uhd-period-8` on four threads:

| Part | Planes | Bytes per pixel |
| --- | --- | --- |
| Pattern detector, each of two | frame map of the frame and of the frame before (6 each), first and last showing (4 each), stripe moves (2), track (8), held polarity (1), grey codes of the frame, of the frame before and of the reference frame (2 each), the axes a plateau claims (1) | 38, 76 for two |
| Pattern scan, shared | chains of four directions (6 each), the staging plane of one direction (6), returned flags (1), new tracks (8) | 39 |
| Code values | R'G'B' of 3 frames, 16 bits per component | 18 |
| Photometry | luminance of 3 frames (4 each), saturated-red flags of 3 frames (1 each) | 15 |
| Detection | three planes of transitions (1 each), the luminance each NHK/JBA transition is measured against (4) | 7 |
| NHK/JBA relaxed tier | strength of the newest runs (4 and 4) and whether the strong one followed a pause (1); its pages stay untouched on still frames | 9 |
| The frame | packed R'G'B', 16 bits per sample | 6 |
| Total | | 170 |

The planes of each tile, such as the motion window's counters, add less than 1 byte per pixel.
The plateau stage of each detector keeps a list of the edges of every row, a 4-byte place and two
1-byte flags per edge: on these stripes, 959 edges per row, about 3 bytes per pixel for both
detectors. The 9 bytes of the relaxed tier are allocated but not resident here. The rest of the
peak is the test's own frames and the pattern set it renders them from, about 100 MB before the
analysis starts. Still frames give no transition, so the run rings never start; on flashing frames each
counting stage adds 32 bytes per pixel or more, as
[Performance](../performance.md#memory-per-pixel) shows.

### Consequences

* Good, because the two tests hold 25% and 22% less, and `uhd-period-8` now fits under the 1.8 GB
  default limit of the test binaries
  ([ADR 0187](0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md)),
  which it exceeded before.
* Good, because an analysis with a pattern detector holds 8 bytes per pixel less, and 41 less for
  each detector after the first.
* Good, because WCAG's adjacent extrema and single-channel legs hold 8 and 4 bytes per pixel less,
  so the flash stages under WCAG hold less too.
* Bad, because 1 GB stays out of reach for 3840 by 2160 under the pattern rule sets: the tests
  hold 0.48 GB more.
* Neutral, because a track's way and its frame share a word, and the analysis of a video longer
  than 2^30 frames already stops before a frame number could reach that bit.

### Confirmation

The pinned digests of `generated_digest.rs`, `result_digest.rs`, the pattern tests and the real
footage pass unchanged, and `every_number_of_threads_gives_the_same_analysis` compares 1, 2, 3 and
16 threads. Compile-time checks next to `Track`, `Extrema` and `ChannelLeg` fail the build when
one of them grows again. The figures of the `seizurecheck` command come back with the inputs and the
command of [Performance](../performance.md#memory-per-pixel). The figures of the two tests came
from a program outside the repository that renders the test's frames and analyses them as
`tests/pattern/support.rs` does, and reads the peak resident set from `/proc/self/status`.

## Pros and Cons of the Options

### Keep the four changes and record what is left

The detectors share the planes that each one sets from its own state before it reads them, and
three per-pixel states drop bytes they never needed.

* Good, because no stage computes anything else, so the results cannot change.
* Bad, because the tests stay at 1.25 and 1.48 GB.

### Build the frame map one direction at a time

The frame map reads the chains of all four directions of a pixel and of its neighbours along the
primary direction, so all four planes of chains exist at once, 24 bytes per pixel. A map built one
direction at a time would keep the best direction so far per pixel and test the neighbours later.

* Good, because it would save up to 18 bytes per pixel, 149 MB at 3840 by 2160.
* Bad, because the neighbour test of a pixel depends on the primary direction, which is known only
  after all four directions, so it needs a second pass over the frame or a plane of its own.
* Bad, because it changes the scan, the most expensive step of the pattern check, and belongs with
  the work on its time.

### Store frame numbers in 16 bits

The first and last showing of a pattern pixel, the step of a track and the run rings hold frame
numbers in 32 bits. Numbers kept relative to a base that moves every 2^15 frames would fit in 16.

* Good, because it would save 4 to 6 bytes per pixel and detector, and half of every run ring on
  flashing content.
* Bad, because every stage that stores a frame would need a pass over its planes each time the base
  moves, and every comparison of frames would change. That is a change of every counting stage,
  not of a layout.

### Keep 8-bit code values in 8 bits

The code values of 8-bit video fit in a byte, and the analysis keeps three frames of them.

* Good, because it would save 9 bytes per pixel on 8-bit content.
* Bad, because the conversion, the red detection and WCAG's gradual red read code values in 16 bits,
  so each would need a second version for 8-bit content, and 10-bit content gains nothing.

## More Information

Measured on an Intel Core Ultra 9 285 in a container, four threads kept on four processors, with `MALLOC_MMAP_THRESHOLD_=131072` as `cargo test` sets it, from a scratch program
that analyses the test's frames as `tests/pattern/support.rs` does. The peak is the process's
peak resident set.

| Test | `main` at e5e5ab2e | This change |
| --- | --- | --- |
| `uhd-period-6` | 1,656.8 MB | 1,249.9 MB |
| `uhd-period-8` | 1,887.9 MB | 1,480.6 MB |

The instructions in user mode fell by 0.1% to 0.2%: 277.3 against 276.7 billion and 426.2 against
425.8 billion. The `seizurecheck` command peaked at 2,926 MiB before and 2,539 MiB after on red
flashes at 3840 by 2160 under the same four rule sets, and at 5,827 and 5,017 MiB under all six on
2 seconds of a 3840 by 2160 clip at 60 frames per second, with the same report.
[Performance](../performance.md#memory-per-pixel) has every selection.

Look at this record again when the pattern scan changes how it builds the frame map, or when the
frame numbers of the counting stages change.
