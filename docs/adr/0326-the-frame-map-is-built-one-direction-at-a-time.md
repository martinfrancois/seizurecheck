---
status: accepted
date: 2026-12-02
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The frame map is built one direction at a time

Narrowed by [ADR 0451](0451-a-row-or-column-chain-finer-than-the-band-yields-to-the-chain-at-right-angles.md):
where the chain along rows or the one along columns is finer than the band, under 3 pixels, and
the other lies in it, the one in the band takes the primary place, and the diagonals inside the band no longer take
it from there. The bit that said a pixel holds the period along rows now says that one of the two
yielded, and a held period of 0 says that the rows have none.

## Context and Problem Statement

The pattern scan wrote the chains of all four directions of a frame into four planes, 6 bytes per
pixel each, and the frame map then read all four at every pixel and the plane of the pixel's
primary direction at its neighbours across the stripe
([ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md)). The detectors share
these planes, so they cost 24 bytes per pixel once, 199 MB at 3840 by 2160.
[ADR 0302](0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md) lists a
frame map built one direction at a time as a way to hold less, and martinfrancois allows a change for
memory to make the analysis up to about 1% slower
([ADR 0323](0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md)). Can the map read one
direction at a time, give the same map and the same tile tests, and stay within that time?

## Decision Drivers

* Every report stays the same byte for byte, on any number of threads.
* A change for memory is kept only when a measurement shows the gain, and it makes the analysis
  at most about 1% slower on any measured content.

## Considered Options

* Read the directions one after the other, and keep per pixel what the map and the tile tests
  need
* Keep the chains of all four directions
* Read two directions at a time

## Decision Outcome

Chosen option: "Read the directions one after the other, and keep per pixel what the map and the
tile tests need", because it holds 14 bytes per pixel less and, in runs alternated with `main` at
9ceed5bd, took between 2.9% fewer and 0.3% more cycles at the median on one thread, and counted
2.6% to 8.3% fewer instructions in the runs that compared the peaks. The reports compared were
the same bytes. On four threads, against `main` at 45f1b4dd, flashing sRGB took between 0.8% less
and 1.3% more wall time at the fewest in three sets of runs, the stripes 3.3% less, and the fast
cuts clip 2.6% more at the fewest and 2.8% at the median, above the 1% that ADR 0323 allows.
On 2026-12-07 martinfrancois accepted that cost for this change alone
([ADR 0359](0359-the-frame-map-built-one-direction-at-a-time-may-take-2-6-percent-more-time.md)).

The scan fills one plane with the chains of a direction, and the map reads it before the next
direction replaces it. A pixel keeps its map pixel, which holds the most pairs of any direction
so far and the chain of its primary direction so far, and 4 bytes beside it:

* whether it has a strong chain so far, and the three agreements of its neighbours across the
  stripe in its primary direction so far;
* which neighbouring tile its neighbour before it across the stripe lies in;
* the period of its own chain along rows until the columns come, then of its own chain down and
  to the right until the other diagonal comes, and whether each exists;
* whether its chains along rows and columns are close, and whether those along both diagonals
  are.

The primary direction is the one with the shortest period among the strong ones, the first on a
tie, so a later direction takes its place only with a shorter period. Its neighbours lie in its
own plane, so they are read when it takes the place, and they replace those of the direction
before. The first direction clears each pixel, and the last one finishes it and adds it to the
tile tests. Between them, a pixel without a chain in a direction is skipped in it; in the last
one it is skipped unless it has a strong chain. Under a rule that counts a chain of no pairs as
strong, no pixel is skipped.

### Consequences

* Good, because the chains take 6 bytes per pixel and what a pixel keeps 4, 10 in place of 24:
  14 bytes per pixel less, 29 MB at 1920 by 1080 and 116 MB at 3840 by 2160, once for all
  detectors.
* Good, because the map no longer reads four planes at every pixel, and in the directions between
  the first and the last skips the pixels without a chain.
* Bad, because the neighbours across the stripe are read for every direction that becomes a
  pixel's primary one so far, not only for the last, and the map passes over the pixels four
  times.
* Bad, because on four threads each pass reads the chains, the map pixels and what the pixels
  keep again, and the threads meet after each pass: the fast cuts clip took 2.6% more cycles at
  the median and 2.6% more wall time at the fewest.
* Bad, because the loop over the pixels is compiled once per direction to stay as fast as the
  loop over all four planes was.
* Neutral, because the memory the command estimates before an analysis
  ([ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md))
  still counts the 14 bytes per pixel. Its figures are measured on whole clips under each rule
  set, and they are measured again with the next memory work, in
  [issue 573, a feature-length film on an ordinary laptop](https://github.com/martinfrancois/seizurecheck/issues/573).

### Confirmation

The tests of `crates/seizurecheck-core/src/pattern/frame_map.rs` give the map the four planes one
after the other. The expected results of the pattern tests and the pinned digests of
`generated_digest.rs` and of the real footage stay as they are. The figures come back with the commands in
[Performance](../performance.md#the-frame-map-one-direction-at-a-time).

## Pros and Cons of the Options

### Read the directions one after the other, and keep per pixel what the map and the tile tests need

One plane of chains, 6 bytes per pixel, and 4 bytes per pixel of what each pixel keeps.

* Good, because it holds 14 bytes per pixel less.
* Bad, because each direction is a pass over the pixels.

### Keep the chains of all four directions

The scan writes four planes and the map reads them once.

* Good, because the map reads each pixel once.
* Bad, because 24 bytes per pixel stay held.

### Read two directions at a time

The scan writes the rows and the columns, the map reads them, then the same for both diagonals.
The checkerboard tests need no period kept between passes.

* Good, because it needs two passes, and 2 bytes per pixel beside the map pixel.
* Bad, because two planes and the 2 bytes are 14 bytes per pixel, 10 less than now, 4 less than
  the chosen option saves.

## More Information

The measurements, their conditions and the commands are in
[Performance](../performance.md#the-frame-map-one-direction-at-a-time). The peak fell by 26.2 to
28.0 MiB at 1920 by 1080 and by 109.8 MiB on 2 seconds of a 3840 by 2160 clip.

Three versions before this one were dropped, all with the same layout. The first read every pixel
in every direction: 10.6% to 24% more instructions. The second skipped the pixels without a chain,
and the third also cleared and counted the pixels in the first and last direction: 7.8% and 5.9%
more cycles on binary noise. Compiling the loop once per direction removed that cost.
