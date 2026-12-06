# Proposal

## Why

An oscillating pattern of coarse stripes between 25% and 40% of the frame passes. The motion
stage sorts each tile by the flips of its pixels, and a pixel flips only when an edge passes it.
Stripes 60 pixels wide that move to and fro by up to 5 pixels cross only the tiles at their
edges; the tiles between see no flip and are stationary. Upright stripes with a period of 120
pixels over 1,440 x 720 pixels of a 1920 x 1080 frame had no changing tile at any offset against
the tiles. Fine stripes that move by 1 pixel left up to a fifth of their area out of the changing
area. The texts give an oscillating pattern the 25% limit.

Issue:
[An oscillating pattern of coarse stripes over 25% passes, because the tiles between its stripe edges are stationary](https://github.com/martinfrancois/seizurecheck/issues/102).

## What Changes

- A pixel that keeps its polarity counts a stripe move once both ends of its stripe have moved
  the same way, or the one end inside the pattern has, with the side a flip of the same move
  would have. A stripe whose ends moved opposite ways changed width.
- A tile is changing when its flips and stripe moves together reach half of its pattern pixels
  within 0.5 s and go against their main direction by more than a quarter, unless its stripes
  changed width more than a quarter as often as they moved. A stripe move never makes a tile
  flow.
- Every pattern failure under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
  names the rule as the interpretation `a-tile-whose-stripes-move-to-and-fro-is-changing`, whose
  lenient reading needs a second pattern check. They also name the reading of ADR 0175, that a
  tile holding a pattern's last lines counts toward the pattern next to it, as
  `an-edge-tile-counts-toward-the-pattern-next-to-it`: leaving such tiles out fails fewer videos
  and needs a second pattern check too, and the reading had no entry yet.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 8 to 9, and that of
  the NHK/JBA guideline from 6 to 7.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: motion sorts each tile by the moves of its stripes' ends as well as its
  flips.

## Impact

`crates/seizurecheck-core/src/pattern/motion.rs` and `detector.rs`, the analysis versions of the four
rule sets with a pattern rule and the results pinned with them, the two interpretations in
`crates/seizurecheck-core/src/rule_set/interpretation.rs` and the table of ADR 0165, ADR 0179,
`docs/architecture/pattern-model.md`, the smoke report digest, and the analysis versions in the
real-footage results.
