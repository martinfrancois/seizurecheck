# Proposal

## Why

[A checkerboard of squares of 2 pixels](https://github.com/martinfrancois/seizurecheck/issues/129)
fails the stationary limit with 100% of the frame wherever its period along the diagonals, 2.83
pixels, lies in the band: on frames of up to 1600 x 900 pixels under the default viewing
condition, and on larger frames seen from closer. Checkerboards do not count under any rule set
(ADR 0097), so this errs on the strict side.

The checkerboard test asks for half of a tile's pixels with chains along both diagonals. Along
each diagonal through a pixel of this checkerboard the squares are either one colour or change at
every pixel, so no pixel has a chain along both, and the test never drops the tile.

## What Changes

- For the checkerboard test, a pixel whose own line along a diagonal has no chain takes the chain
  of the line through the pixel to its left, or else to its right. Along a diagonal the lines lie
  0.71 pixels apart and the samples on them 1.41.
- A checkerboard of squares of 2 pixels passes with the warning for an uncounted pattern on every
  frame size. Lines one pixel wide at 45 degrees still fail.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 11 to 12, and that of
  the NHK/JBA guideline from 9 to 10.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a checkerboard of squares of 2 pixels is not counted on any frame.

## Impact

`crates/seizurecheck-core/src/pattern/frame_map.rs`, the analysis versions of the four rule sets with
a pattern rule and the results pinned with them, ADR 0097 and ADR 0209,
`docs/architecture/pattern-model.md`, the smoke report digest, and the real-footage results.
