---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Check coherence on adjacent diagonal lines

## Context and Problem Statement

At 71fcb9ed and after the dot-row correction, full-frame equal-width black and white
gratings at pitch 3 and -23 degrees give no stationary failure at the two reported phases.
Their pattern pixels fail coherence or split into small connected areas.
[Issue 255](https://github.com/martinfrancois/seizurecheck/issues/255)

For a diagonal scan, the perpendicular neighbour is two scan lines away. At this angle,
its displacement crosses 543/1024 of a pixel across the stripes, so only about 65% of
the pixels retain their polarity. A horizontal step crosses 400/1024 of a pixel and
retains about 74%, above the existing seven-tenths coherence threshold.
How should the coherence test account for the adjacent diagonal line?

## Decision Drivers

* Fine gratings need the same geometric opportunity to continue onto the next scan line
  that upright and level gratings have.
* Noise and checkerboard exclusions and the area limits retain their expected behavior.
* Agreement must use a consistent neighbour choice across a tile.

## Considered Options

* Count adjacent-line choices separately for fine diagonal chains
* Accept whichever neighbour agrees at each pixel
* Lower the coherence share

## Decision Outcome

Chosen option: "Count adjacent-line choices separately for fine diagonal chains", because
each choice tests continuity on an adjacent line without choosing by polarity at each pixel.

### Consequences

* A tile holds three agreement counts. The first uses the ordinary neighbour, including
  the verified-dot-row fallback of ADR 0245. For a diagonal scan with a mean period below
  four pixels, the other two use the horizontal and vertical steps to the adjacent line.
* A tile passes when at least one count reaches seven tenths of its strong pixels.
  Other chains contribute their ordinary agreement to all three counts.
* The comparison still requires a strong chain in the same scan direction and with the
  same polarity. Checkerboard classification and area accounting still apply.
* A fine diagonal strong-chain pixel requires two additional neighbour lookups. Tile counters
  and their per-band sums use two additional integers.

### Confirmation

The public-Analyzer tests in tests/pattern/fine_gratings.rs require stationary failures at
both reported phases and at pitches 3 and 4, stripe angles of 20, 23, 26 and 45 degrees,
both diagonal slopes and both axis orders. A partial pattern below the stationary area
limit must pass. The existing synthetic set, warning and shape tests retain the texture
and threshold controls. The fine-dot tests retain the dot-row correction.

## Pros and Cons of the Options

### Count adjacent-line choices separately for fine diagonal chains

Keep the original neighbour count and separately count agreement on the two ways to reach
an adjacent diagonal scan line when the mean period is below four pixels. Apply the existing
share to each count over the whole tile.

At most 22.5 degrees separate a stripe normal and its nearest scan direction. The
perpendicular diagonal step crosses at most sqrt(2) * sin(22.5 degrees), about 0.5412
pixel, across the stripe. For equal light and dark widths, its maximum disagreement is
twice that distance divided by the physical pitch. The period measured along the scan is
the physical pitch divided by cos(angle), so the maximum disagreement is
2 * sqrt(2) * tan(22.5 degrees) divided by that measured period. It exceeds three tenths
only below about 3.91 pixels. Four pixels is the next whole-pixel boundary. This bound
limits the extra neighbours to chains where the two-line step itself can defeat the
coherence share.

Applying the extra neighbours at all periods made grey noise in cells of 12 pixels fail
under ITU-R, Ofcom and NHK/JBA. That noise has long chains, so it keeps the original
coherence test under the four-pixel bound.

* Good, because both reported phases now produce four stationary failures.
* Good, because summing counts before choosing a neighbour keeps the result independent
  of the number of processing bands and threads.
* Bad, because the extra lookups add work for diagonal strong chains.

### Accept whichever neighbour agrees at each pixel

Combine the two adjacent-line comparisons into one per-pixel agreement flag.

* Bad, because neighbouring pixels can choose different directions just to match polarity.
  That rewards noise instead of testing whether a row continues.

### Lower the coherence share

Reduce the required share below seven tenths so that the existing two-line neighbour passes.

* Bad, because the seven-tenths value was chosen against noise controls. The missing
  adjacent line has a geometric correction that keeps that threshold.

## More Information

The failing regression returned stationary-failure counts [0, 0] before the change
and [4, 4] after it. Each picture is 640 by 360, held for two frames at 2 fps.
White pixels satisfy abs((400*x + 943*y + phase) modulo 3072 - 1536) <= 768,
with phase 5811 or 2013.

The bounded correction passed all 118 definitions in the synthetic pattern set. This
includes the grey-noise case that rejected applying the adjacent-line choices at all
periods. The angle, pitch and phase checks cover 64 full-frame gratings, and eight
partial-area cases pass.

Release measurements compared a local build of the dot-row checkpoint with this correction on a
shared host. Each picture ran back-to-back on both builds, with the order reversed in
the middle of three rounds. Runs used four threads and kept the fastest of two repeats.
Full HD pictures used 20 frames, and the 640 by 360 fine grating used 50 frames.
Median pattern-check times in ms/frame were 66.9 and 68.2 for turned dots, 25.4 and
29.5 for grey, 88.9 and 85.9 for binary noise, and 13.1 and 15.2 for the fine grating.
