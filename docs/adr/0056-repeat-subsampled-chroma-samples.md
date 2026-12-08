---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Repeat subsampled chroma samples instead of interpolating them

Narrowed by [ADR 0246](0246-read-additional-chroma-layouts-with-sample-repetition.md), which extends sample repetition to 4:1:1, 4:1:0 and 4:4:0.


## Context and Problem Statement

Most video stores its two chroma planes at half the width of the picture, and often at half the
height too. Photometry needs R'G'B' for every pixel, so each pixel needs a Cb and a Cr value. The
analysis model asked for one fixed integer filter and left the choice to the change that adds
colour conversion to the core, which is the change this record belongs to. A frame does not carry
where its chroma samples sit between the luma samples, and files disagree: MPEG-2 and H.264 put
them on the left edge of a pixel pair, JPEG and MPEG-1 in the middle, and UHD files often in the
top left corner. Which filter does the colour conversion stage use?

## Decision Drivers

* The result must be the same on every platform, so the filter is integer arithmetic.
* The stage must not create colours the file does not hold. The analysis model keeps its spatial
  pre-filter stage empty for the same reason: a blur would move flash areas across a limit.
* No verdict on the reference set may depend on the choice without a measurement.
* Maintainability comes before speed, and both before a filter nobody can test yet.

## Considered Options

* Repeat each chroma sample over the pixels it covers
* Linear interpolation for one assumed chroma position
* Linear interpolation for the chroma position of each file
* No filter in the core: the decoder hands over full-resolution chroma

## Decision Outcome

Chosen option: "Repeat each chroma sample over the pixels it covers", because it is exact integer
arithmetic with no rounding at all, adds no colour the file does not hold, is at most one chroma
sample off for every chroma position, and no test video can tell the options apart today: all 346
of Trace's definitions are R'G'B'.

A pixel at column `x` and row `y` takes the chroma sample at column `x >> 1`, and with 4:2:0
chroma at row `y >> 1`.

### Consequences

* Good, because the conversion needs no filter state, no edge rule and no chroma position.
* Good, because a flat area keeps exactly the colour the encoder stored.
* Bad, because a sharp colour edge lands up to one pixel away from where a display that
  interpolates shows it. The saturated-red flag of the pixels along such an edge can differ from
  an interpolating reader. Flash area is counted against a quarter of the frame or of a window of
  341 by 256 pixels, so one column or row of pixels is a small share of either.
* Bad, because the luminance of a pixel next to a colour edge is not the one a display shows.
  Luma is stored at full resolution, so the error is the part of luminance that chroma carries.
* Bad, because an interlaced 4:2:0 frame is read like a progressive one. Its chroma rows belong
  to one field each, so the file pairs rows 0 and 2 with the first chroma row, and this rule
  pairs rows 0 and 1, which come from two fields. The analysis model analyses interlaced frames
  as decoded until its de-interlacing stage is measured, and this error goes with that open
  point.

### Confirmation

The tests `with_420_chroma_four_pixels_share_one_chroma_sample`,
`with_420_chroma_the_third_row_takes_the_second_chroma_row` and
`with_422_chroma_two_pixels_of_a_row_share_one_chroma_sample` in
`crates/seizurecheck-core/tests/conversion.rs` pin the rule. `rgb_row` in
`crates/seizurecheck-core/src/conversion.rs` is the one place that implements it.

## Pros and Cons of the Options

### Repeat each chroma sample over the pixels it covers

Every pixel of a pair, or of a block of two by two, gets the same Cb and Cr.

* Good, because it has no rounding and no parameters.
* Good, because it is the fastest option: one shift per index.
* Bad, because colour edges are blocky by one pixel.

### Linear interpolation for one assumed chroma position

A two-tap filter with weights 3 and 1 vertically and an average horizontally, as for the chroma
position of H.264, applied to every file.

* Good, because it is closer to what a display shows for most SDR video.
* Bad, because it is wrong by up to half a chroma sample for JPEG, MPEG-1 and UHD files, which is
  no better than repeating.
* Bad, because it mixes neighbouring colours, and a mix of a saturated red and its neighbour is a
  colour the file does not hold.

### Linear interpolation for the chroma position of each file

The frame would carry the chroma position, and the filter weights would follow it.

* Good, because it is the most faithful to the file.
* Bad, because many files do not state the position, so a default and an interpretation would be
  needed on top.
* Bad, because it is four filters to test with no test video that can check any of them.

### No filter in the core: the decoder hands over full-resolution chroma

The frame type would take 4:4:4 planes only, and the decoding crate would upsample.

* Good, because the core has one layout less to check.
* Bad, because the filter would then be FFmpeg's, whose result depends on its version and build
  options, and the verdict with it.
* Bad, because every other front end, such as the test generator, would need its own copy of the
  filter.

## More Information

The change that adds the decoder knows the chroma position of each file and can replace this
record. Look at it again when the test generator makes Y'CbCr threshold tests with subsampled
chroma, or when the measurement of real footage shows a verdict that depends on a colour edge. A change of the filter can alter verdicts and
raises the analysis version of every rule set.
