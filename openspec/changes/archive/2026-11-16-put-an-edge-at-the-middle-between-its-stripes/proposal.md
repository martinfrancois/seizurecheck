# Proposal

## Why

Two defects of the pattern scan make still patterns fail as changing, on the strict side:

- [a still pattern in compressed video](https://github.com/martinfrancois/seizurecheck/issues/156):
  the scan puts an edge on the shoulder of a soft edge, and compression that makes the edge
  sharper at each I-frame and softer after it moves that shoulder, so the motion stage reads
  stripes that move to and fro. 17 of 150 encoded still patterns over 30.6% of the frame fail by
  it.
- [still fine stripes just over the critical difference under noise](https://github.com/martinfrancois/seizurecheck/issues/157):
  with the edge on the shoulder the light and the dark stripes differ in width, the flips of
  noise at the edges have a side, and the tile flows by them with no edge that moves, which
  ADR 0167 makes changing. 3 more of the 150 fail by it.

## What Changes

- After the scan finds an edge, the edge moves to the first sample on its new stripe's side of
  the middle between the extremes of the stripes before and after it, in luminance. The edges,
  chains and pairs stay the ones the critical difference finds.
- 30 of the 43 encoded still patterns that fail today pass, among them all 20 at noise strengths
  0 to 4. 4 videos of one picture as MPEG-2 at 3 Mb/s newly fail, issue 205.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 14 to 15, and that of
  the NHK/JBA guideline from 12 to 13.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a still pattern whose edges get sharper and softer stays stationary, and
  still fine stripes with soft edges under noise are stationary, not changing.

## Impact

`crates/seizurecheck-core/src/pattern/scan.rs`, the analysis versions of the four rule sets with a
pattern rule and the results pinned with them, ADR 0096, ADR 0167 and ADR 0207,
`docs/architecture/pattern-model.md`, the smoke report digest, and the real-footage results.
