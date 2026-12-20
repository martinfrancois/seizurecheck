---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The frame map reaches every end of a stripe on its line

## Context and Problem Statement

For each sample of a stripe the pattern scan keeps the distance to the first and to the last
sample of the stripe, and the mean period of its chain. The motion stage reads the ends of a
stripe from those distances, and a pixel whose stripe has both ends out of reach counts as
changing, because nothing can show it still
([ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md), issue 139).
The distances took one byte each, so they reached 254 samples, and the period took 16 bits of
1/16 pixel, so it stopped at 4,095.9375 pixels.

Since the default band takes its coarse end from 9 picture heights
([ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)), stripes
that wide are in the band by default in frames wider than about 4,700 pixels.
[Issue 518](https://github.com/martinfrancois/seizurecheck/issues/518) measured two errors. Still
gratings of 1,400 and 1,440 pixels a pair over a 7680 x 4320 frame got a changing-pattern
failure on 27.5% and 29.2% of the frame beside the stationary one, so ISO 9241-391 failed them
where its nine pairs pass six. A still grating of 5,000 pixels a pair over a 30,000 x 64 frame
reported a period of 4,095.9375 pixels and the wrong cycles per degree.

How far does the frame map reach, and how does it hold that reach?

## Decision Drivers

* A grating that does not move is a stationary pattern in each text, and its verdict must not
  depend on the width of its stripes.
* The oscillating wide stripes of issue 139 must still fail.
* The scan is about half of the processor time of an analysis (issue 154), and the frame map
  is held per pixel. Memory and time per pixel count.
* Integer arithmetic only, so that every platform gives the same verdict.
* No verdict changes on the frames that the reference media hold, up to 3840 x 2160.

## Considered Options

* Two bytes for each distance and 20 bits for the period, in 8 bytes a sample
* Two bytes for each distance and 32 bits for the period, in 12 bytes a sample
* Distances in coarser steps when the band reaches past 510 pixels a stripe
* A pixel with no end in reach is changing only when an edge of its stripe moved
* Keep the reach and document the limit

## Decision Outcome

Chosen option: "Two bytes for each distance and 20 bits for the period, in 8 bytes a sample",
because it removes both errors on every line shorter than 65,536 samples, keeps the rule of
ADR 0167 as it is, and costs 2 bytes per sample.

A sample of the scan and a pixel of the frame map each hold the pairs of the chain in a byte,
the flags in a byte, the two distances in 16 bits each and the low 16 bits of the period. The
flags used at most four of their eight bits, and the top four now hold bits 16 to 19 of the
period.
`OUT_OF_REACH` is 65,535 samples and the longest period 65,535.9375 pixels. A sample grows from
6 to 8 bytes. The compact planes of the fast scan keep 14 bits of the period, as before: they
serve only a band whose coarse end is shorter than 1,024 pixels a pair, where every period of a
chain fits. The checkerboard test compares the periods in all 20 bits, and keeps the top four of
the period it holds between directions in the unused top of a byte, so what a pixel keeps
between directions stays 4 bytes. The fast lanes that bound the covered pixels keep a period in
16 bits, so a band whose fine end lies at 4,096 pixels or more reads its lines in full.

ADR 0167 keeps its rule for a pixel with no end in reach. That pixel now has a stripe at least
131,071 samples wide.

This narrows ADR 0167: the reach of the frame map is 65,535 samples, not 255.

The tests use frames of 7680 x 240 and 30,000 x 64 in place of the issue's 7680 x 4320. The band
follows the larger of a frame's two scales to 1920 x 1080, here the width, so 7680 x 240 has the
band of 7680 x 4320 and the same stripes. A frame of 7680 x 4320 holds 33 million pixels, and the
tests of the core run under a memory limit of 900 MB per processor
([ADR 0305](0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md)).

### Consequences

* Good, because still gratings with stripes wider than 510 pixels are a stationary pattern and
  nothing else. At 7680 x 4320, gratings of 1,400 and 1,440 pixels a pair fail ITU-R, Ofcom and
  NHK/JBA for a stationary pattern and pass ISO, as the texts say.
* Good, because a period up to 65,535.9375 pixels is reported in full, and its cycles per degree
  with it.
* Good, because ADR 0167 is unchanged, and the oscillating wide stripes of issue 139 still fail.
* Bad, because each sample of the scan and each pixel of the frame map holds 2 bytes more. From
  the types, each detector holds 4 bytes per pixel more, in its frame map and the map of the
  frame before, and the detectors share 8 more, in the chains, the staging plane and the two
  planes a detailed scan stages the diagonals in. Rule sets with the same pattern rule share a
  detector, so the four rule sets with a pattern rule have at most four: 12 bytes per pixel under
  one such rule set and at most 24 under all four, 25 MB and 50 MB at 1920 x 1080. The figures in `crates/seizurecheck-cli/src/memory.rs` are 10% above the peaks measured
  ([ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md)),
  26 bytes per pixel or more under one such rule set and 86 under all six, so they stay.
* Neutral, because on a line of 65,536 samples or more the old limit stays at that reach: a
  stripe at least 131,071 samples wide still has pixels with no end in reach.

### Confirmation

`crates/seizurecheck-core/tests/pattern/coarse_stripes.rs` holds the two tests of the issue:
`still_stripes_wider_than_510_pixels_are_a_stationary_pattern`, gratings of 1,400 and 1,440
pixels a pair over 7680 x 240, and `a_period_longer_than_4096_pixels_is_measured_in_full`, a
grating of 5,000 pixels a pair over 30,000 x 64 whose failures report 80,000 sixteenths of a
pixel. `stripes_wider_than_the_frame_map_reaches_are_changing_when_they_oscillate` in
`tests/pattern/oscillation.rs` still fails the oscillating stripes of issue 139. The unit tests
of `pattern/motion.rs` pin the reach at `OUT_OF_REACH` and one sample less.

## Pros and Cons of the Options

### Two bytes for each distance and 20 bits for the period, in 8 bytes a sample

Each distance to an end of the stripe takes 16 bits, and the period takes 20 bits split over a
16-bit field and the top 4 bits of the flags byte.

* Good, because both wrong results of issue 518 go away on every line shorter than 65,536
  samples.
* Good, because the sample stays a multiple of its alignment, 8 bytes, with no padding.
* Bad, because the period is split over two fields and needs a function to read.

### Two bytes for each distance and 32 bits for the period, in 12 bytes a sample

Each distance takes 16 bits and the period a whole 32-bit field.

* Good, because every field is whole.
* Bad, because the sample grows by 6 bytes in place of 2, three times the extra memory, for
  periods of 65,536 pixels or longer, which only a line longer than the distances reach can
  hold.

### Distances in coarser steps when the band reaches past 510 pixels a stripe

The distances keep one byte each, and count in steps of 2, 4 or more samples when the band's
coarse end needs a longer reach.

* Good, because the sample keeps its 6 bytes.
* Bad, because the ends of a stripe would be known only to a step, and the motion stage reads
  a move of one sample at an end.
* Bad, because the period would still stop at 4,095.9375 pixels.

### A pixel with no end in reach is changing only when an edge of its stripe moved

The option issue 139 names: the motion stage reads a pixel with no end of its stripe in reach as
still, unless an edge of its stripe moved between the two frames.

* Good, because the sample keeps its 6 bytes.
* Bad, because it changes the strict reading of ADR 0167 for every frame, where the issue is in
  frames wider than 4,700 pixels, and a pixel 255 samples from both ends still cannot see the
  edges that moved.
* Bad, because the period would still stop at 4,095.9375 pixels.

### Keep the reach and document the limit

The frame map stays as it is, and the docs name the frame widths at which a still coarse
grating reads as changing.

* Good, because nothing changes.
* Bad, because ISO fails gratings that its words pass, on frames that 8K video has.

## More Information

On the Trace media every result digest stays, and only the pinned analysis versions move. The
synthetic set of `docs/research/data/pattern-synthetic-set.json` keeps every verdict: its frames
are at most 3840 pixels wide, where no stripe of the band is wider than 510 pixels. On the 55
real-footage clips of `docs/reference-set/real-footage-results.toml` none of the 330 verdicts
changes. Their 29 report digests change because a report records the analysis versions and the
text of the interpretation `a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn`, which
now names the reach of 65,535 samples.

The scan's hot loops write samples of 8 bytes in place of 6. The hosted benchmark measures the
cost; no local measurement was taken.
