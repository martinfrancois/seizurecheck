---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pattern area is the pixels of one connected pattern, as a share of the frame

Narrowed by [ADR 0175](0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md):
the area of a pattern also counts the pixels of its edge tiles, and which tiles form a pattern does
not change.

## Context and Problem Statement

The texts limit the share of the screen that a pattern occupies: more than 40% when
stationary, more than 25% when changing (Ofcom Annex 1, paragraph 5.1; ITU-R BT.1702-3,
Attachment 1 to Annex 1; ISO 9241-391, 5.3.1). None says how to measure it. Open are: which
pixels belong to a pattern, whether two patterns in one picture add up, and what an object in
front of a pattern does.

Published tools:

- The Harding FPA manual reports a pattern's area in percent with a mask over the picture. It
  says text or objects in front can split a pattern into two or more regions, each of which may
  then have fewer than six light-dark bars.
- EA IRIS takes the largest group of similar shapes and measures the smallest rotated rectangle
  around it.

## Decision Drivers

* Ofcom and ITU-R speak of one pattern and of the area it occupies, and ISO 5.3.1 does the same
  in its own words.
* The order of sources in the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md).
* Areas are pixel counts
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* The whole frame is analysed ([ADR 0036](0036-analyse-the-whole-frame.md)).

## Considered Options

* Sum of all pattern pixels in the frame
* Pixels of each connected pattern on its own
* Bounding rectangle of each pattern

## Decision Outcome

Chosen option: "Pixels of each connected pattern on its own", because the texts speak of one
pattern and of the area it occupies, and both published tools measure one pattern at a time
(step 1c).

- A pattern pixel is a pixel between the first and the last edge of a chain that the detector
  counts ([ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md)). Light and dark
  stripes both count. The surround outside the outermost edges does not.
- The frame is cut into square tiles of
  `tile = max(8, (2 * width + 120) div 240, (4 * height + 135) div 270)` pixels: 16 pixels
  scaled with the frame and rounded half up, 16 at 1920 x 1080. A tile that holds at least one
  pattern pixel is a pattern tile. Tiles that share a side belong to the same pattern.
- The area of a pattern is the number of its pattern pixels. It is compared with the pixel count
  of the whole frame: `5 * area > 2 * total` for 40%, `4 * area > total` for 25%.
- An object in front of a pattern splits it when a whole row or column of tiles between the
  parts has no pattern pixel. A gap of 31 pixels or more at 1920 x 1080 always splits, and a gap
  under 16 pixels never does.
- Two patterns of different direction or stripe width that touch are one pattern.

Deciding steps. One pattern at a time is the texts' wording, and both published tools measure
that way (step 1c). No source gives the distance at which two striped areas are one pattern
(steps 1a to 1d), so the tile size is seizurecheck's own. Step 2 ran the 90 generated tests without
motion with tiles of 8 and of 32 pixels in place of 16. Tiles of 8 and of 16 pixels get every
test right. Tiles of 32 pixels fail grey noise in cells of 12 pixels, with 42.9% of the frame in
one pattern. A larger tile joins striped areas across a wider gap, which is the stricter
reading for area, so 16 pixels is the strictest of the three that keeps every negative passing
(step 3). The size stays an open point.

What is left (step 4): when no single pattern exceeds a limit and the sum of all patterns in the
frame does, the verdict is a pass and the result carries a warning with the sum. No text says
whether separate patterns add up.

### Consequences

* Good, because the area is an exact pixel count and the same on every platform.
* Good, because captions over a pattern take out only the pixels they cover.
* Bad, because a picture with two striped areas of 22% each passes, although 44% of the screen
  is striped. The warning shows it.
* Bad, because the tile size decides what splits a pattern, and no source gives it. It is in the
  open points of the pattern model.
* Neutral, because a ring-shaped pattern counts by its own pixels and not by the hole in its
  middle.

### Confirmation

Tests the implementation generates, from the
[pattern model](../architecture/pattern-model.md#tests-seizurecheck-must-generate): stationary
stripes over exactly 40% of the frame pass and over 40.04% fail; two patterns of 22.3% each,
372 pixels apart, pass with the warning; one pattern of 44.2% fails; the same pattern passes
when a grey bar 64 pixels wide cuts it in two and fails with a bar 8 pixels wide.

## Pros and Cons of the Options

### Sum of all pattern pixels in the frame

Every pattern pixel of the frame counts toward one total.

* Good, because it is the strictest reading and needs no regions.
* Bad, because small unrelated textures add up: five signs with stripes would be one pattern.
* Bad, because both published tools measure a pattern, not a frame.

### Pixels of each connected pattern on its own

Each group of connected pattern tiles is measured alone, by its pattern pixels.

* Good, because it follows the words of the texts.
* Good, because it agrees with the Harding FPA manual on patterns that an object splits.
* Bad, because it is more lenient than the sum when a picture holds several patterns.

### Bounding rectangle of each pattern

The area would be the smallest rectangle around a pattern, as in IRIS.

* Good, because holes and captions inside a pattern would not reduce its area.
* Bad, because an L-shaped or ring-shaped pattern would count pixels it does not occupy.
* Bad, because one stray tile far from a pattern would grow its rectangle.

## More Information

The prototype's numbers for these tests are in the
[pattern prototype](../research/pattern-prototype.md).

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
