# Proposal

## Why

[A pattern just over a quarter of the frame passes](https://github.com/martinfrancois/seizurecheck/issues/159)
when its side cuts a stripe near the width a chain still takes: upright stripes with a period of
120 pixels over 25.009% of the frame, whose side cuts the first stripe to 15 pixels, that move a
pixel each way once a second. At 14 pixels the cut stripe makes a period of 74 next to 120,
outside the tolerance of 3/8, and leaves the pattern for half a second at a time, so it never
counts and the pattern counts as 24.6% of the frame.

## What Changes

- A chain takes one stripe that the side of a pattern cuts at each end, whatever the tolerance
  says of its period, when that stripe is no wider than its neighbour of the same sense. The
  frame's edges keep their own rule.
- The scene of the issue fails, and so do still and moving rectangles over a quarter of the
  frame whose side cuts the first stripe to any width.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 18 to 19, and that of
  the NHK/JBA guideline from 16 to 17.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a stripe that the side of a pattern cuts belongs to the pattern at any
  width.

## Impact

`crates/seizurecheck-core/src/pattern/scan.rs`, the analysis versions of the four rule sets with a
pattern rule and the results pinned with them, ADR 0096 and ADR 0219,
`docs/architecture/pattern-model.md`, `docs/what-a-pass-does-not-cover.md`, the smoke report
digest, and the real-footage results.
