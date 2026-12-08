---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pixel takes the diagonal chain of the pixel beside it in the checkerboard test

## Context and Problem Statement

[ADR 0097](0097-checkerboards-are-not-counted.md) drops a tile as a checkerboard when at least
half of its pixels with a strong chain have chains of close period along the row and the column,
and at least half along both diagonals. Each pixel is tested on its own lines.

A checkerboard of squares of 2 pixels fails that test
([issue 129](https://github.com/martinfrancois/seizurecheck/issues/129)). Along each diagonal
through a pixel the squares are either one colour or change at every pixel: where `x - y` is
even, the line down and to the right stays one colour and the line down and to the left
alternates, and where it is odd, the other way round. No pixel has a chain along both diagonals,
so the share that ADR 0097 asks for is 0 in every tile. Every pixel takes the alternating
diagonal as its primary direction, with a period of 2 samples, 2.83 pixels, and the tile reads
as stripes at 45 degrees of lines one pixel wide.

At 1920 x 1080 under the default viewing condition 2.83 pixels is finer than the band, which
ends at about 3.26 pixels, so `checker-2` of the synthetic set passes for that reason and not by
the checkerboard test. On smaller frames, or under a stated viewing condition that puts 2.83
pixels inside the band, the still checkerboard fails the stationary limit of ITU-R, Ofcom, ISO
and NHK/JBA with 100% of the frame. Measured on the code before this change, for 16 frames at
30 frames per second: 64 x 36, 128 x 72, 256 x 144, 640 x 360, 1280 x 720 and 1600 x 900 all
fail. This
errs on the strict side. ADR 0097 and the pattern model say that checkerboards do not count, and
the detector does not keep to that for squares of 2 pixels.

How does the checkerboard test see the two diagonals of a checkerboard whose squares are as
small as the diagonal step?

## Decision Drivers

* Checkerboards do not count, under every rule set
  ([ADR 0097](0097-checkerboards-are-not-counted.md)).
* Stripes at 45 degrees must still count, also lines one pixel wide, and so must rows of dots
  ([ADR 0097](0097-checkerboards-are-not-counted.md)). Any fix drops more tiles, so it errs
  toward passing, and the synthetic set has to show what it costs
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md), step 2).
* No new number.
* The same result on any number of threads
  ([ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).

## Considered Options

* A pixel whose own diagonal has no chain takes the chain of the pixel to its left or right
  along that diagonal
* The two diagonals counted per tile, each on at least half of the strong pixels, with close
  mean periods
* Leave the test as it is and list the case as a known limit

## Decision Outcome

Chosen option: "A pixel whose own diagonal has no chain takes the chain of the pixel to its left
or right along that diagonal", because it is the only option measured that passes the
checkerboard of squares of 2 pixels on every frame size, needs no new number, and leaves every
other verdict of the synthetic set as it is.

The rule. For the checkerboard test, a pixel lies on a chain along a diagonal when the line of
that diagonal through it has a chain of 2 or more pairs, or else the line through the pixel to
its left, or else the line through the pixel to its right. The period is that chain's. The rest
of ADR 0097's test stays: half of the strong pixels of the tile with close chains along the row
and the column, and half with close chains along both diagonals.

Why the pixel beside. Along a diagonal the samples lie 1.41 pixels apart and the lines 0.71
pixels apart. The line through the pixel beside passes nearer to the pixel than the next sample
along its own line, so a chain there runs past the pixel at the sampling distance of the scan.
Rows and columns lie a whole pixel apart and are 1 pixel steps long, so they take no neighbour.
In a checkerboard of squares of 2 pixels each pixel has a chain along one diagonal of its own,
and along the other through the pixel beside it, of the same period: every pixel counts toward
both diagonals and the tile is dropped.

The pixel to the left comes before the pixel to the right, a fixed order so that every run
gives the same result. Where the pixel's own line has no chain and both neighbours have one of
different periods, a frame and its mirror image can count that pixel differently.

Lines one pixel wide at 45 degrees, light on every fourth line, still count. Along the
diagonal they lie on, no line has an edge, so no pixel gets a chain there from any neighbour.
The test in `warnings.rs` holds that they fail on the same six frame sizes.

### Consequences

* Good, because a checkerboard of squares of 2 pixels passes with the warning for an uncounted
  pattern on every frame measured, as ADR 0097 says it should.
* Good, because no verdict of the synthetic set changes but that of `checker-2` under a viewing
  condition that puts its diagonal period in the band.
* Bad, because more pixels count toward the diagonal pair, so a tile is dropped a little more
  often: the largest pattern of the synthetic set's spiral loses up to 0.25% of the frame and
  that of the dots at 45 degrees 0.10%, all of them far over their limit. A pattern just over a
  limit whose tiles sit at the edge of the checkerboard test could pass where it failed.

### Confirmation

`a_checkerboard_of_squares_of_2_pixels_is_an_uncounted_pattern_on_any_frame` and
`lines_one_pixel_wide_at_45_degrees_count_on_the_same_frames` in
`crates/seizurecheck-core/tests/pattern/warnings.rs`, and the synthetic set in `synthetic.rs`.
`diagonal_period` in `crates/seizurecheck-core/src/pattern/frame_map.rs` points here.

## Pros and Cons of the Options

### A pixel whose own diagonal has no chain takes the chain of the pixel to its left or right along that diagonal

The rule above. A pixel with a chain of its own keeps it.

* Good, because it is exact on the case: every pixel of the checkerboard counts toward both
  diagonals, whatever the size of the tile.
* Good, because the reason is the geometry of the scan, not a new share.
* Bad, because a pixel can now count a chain that does not pass through it.

### The two diagonals counted per tile, each on at least half of the strong pixels, with close mean periods

The tile counts its strong pixels with a chain along each diagonal apart, and the mean period
of each, and is two-directional when both counts reach half and the means are close.

* Good, because it needs no neighbour.
* Bad, because a checkerboard of squares of 2 pixels has a chain along each diagonal on exactly
  half of the pixels, the limit itself. On a tile with an odd side one diagonal holds one pixel
  less: measured, the checkerboard still failed at 1280 x 720, whose tiles are 11 pixels wide.
  Lowering the share would be a new number.
* Bad, because rows of dots and other arrangements with chains along each diagonal on half of
  their pixels would be dropped as well.

### Leave the test as it is and list the case as a known limit

Each pixel keeps testing its own lines, and the pattern model lists the checkerboard of squares
of 2 pixels as a known limit.

* Good, because no verdict changes.
* Bad, because a still checkerboard fails a limit that ADR 0097 says it is exempt from, on
  every frame of up to 1600 x 900 pixels and on larger frames seen from closer.

## More Information

Measured on the code of this change and on `main` at
[the commit that added ADR 0167](https://github.com/martinfrancois/seizurecheck/commit/96f9891), with every test of the
synthetic set that names no viewing condition, under the default viewing condition and under a
stated screen of 1,600 x 900 mm seen from 2,400 mm, where 2.83 pixels lies in the band. Under
ITU-R BT.1702-3:

| Test | Viewing condition | Before | With this change |
| --- | --- | --- | --- |
| `checker-2` | stated | fails, 100% of the frame | passes, 100% of the frame in two-directional tiles |
| `checker-3` | both | passes, the coherence test drops 100% | passes, also 100% in two-directional tiles |
| `checker-4` | both | passes, 99.96% two-directional | passes, 100% |
| `spiral` | default and stated | fails with 95.23% and 95.15% | fails with 95.14% and 94.90% |
| `concentric` | default and stated | fails with 94.64% and 94.61% | fails with 94.57% and 94.45% |
| `dots-square-45` | both | fails with 99.97% | fails with 99.87% |
| `noise-grey-cell-12` | default and stated | passes, 55.99% of patterns that add up | passes, 55.39% and 55.14% |
| `rings-flowing-out` | both | passes, flowing over 93.2% | passes, flowing over 93.1% and 93.0% |

The other tests of the set that changed at all are the binary and grey noise tests, whose
share of pixels in two-directional tiles grows by at most 1 point; their verdicts and warnings
stay. Every other test gives the same result to the byte.

ADR 0097 says that squares of 2 and 3 pixels never reach the checkerboard test at 1920 x 1080.
That holds for squares of 2 pixels under the default viewing condition. Squares of 3 pixels now
also read as two-directional in every tile, as the table shows, and the coherence test of ADR
0096 drops them as before, so their verdict and warning stay.
