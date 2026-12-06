# Proposal

## Why

A pattern that reverses in contrast just over the 25% limit can pass, depending on where its scan
lines start and end against the tiles. A tile that holds only the first or last few pixels of
its stripes sees every flip on one side and none deep, so the motion stage sorts it as flowing,
and flowing tiles count toward no limit. Upright stripes with a period of 20 pixels over
`rect(110, 110, 804, 645)` of a 1920 x 1080 frame, 25.009%, reversing every 8 frames, pass under
all four rule sets with a pattern rule. Reversing patterns lost up to 0.417% of a 1920 x 1080
frame and 0.832% of a 640 x 360 frame that way, coarse ones up to 26.1% of their own area, and
oscillating patterns up to 1.391% and 4.709%.

Issue:
[A reversing pattern just over 25% passes when an end tile holds only the first or last pixels of its stripes](https://github.com/martinfrancois/seizurecheck/issues/92).

## What Changes

- A flip whose stripe keeps the same distance to its start and to its end in both frames is
  deep.
- A tile that is flowing by its own flips is changing when its flips and those of the next tile
  along its main direction, on the side its stripes continue to, go against its direction by
  more than a quarter.
- Every pattern failure under those four rule sets names the two rules as interpretations,
  `a-flip-that-keeps-both-stripe-ends-is-deep` and `an-end-tile-is-judged-with-the-tile-ahead`,
  whose lenient readings need a second pattern check.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 7 to 8, and that of
  the NHK/JBA guideline from 5 to 6.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a new requirement that a pattern's motion does not depend on where it lies
  against the tiles.

## Impact

`crates/seizurecheck-core/src/pattern/motion.rs`, `frame_map.rs` and `scan.rs`, the analysis versions
of the four rule sets with a pattern rule and the results pinned with them, the two
interpretations in `crates/seizurecheck-core/src/rule_set/interpretation.rs` and the table of ADR
0165, which every pattern failure of those rule sets now names, ADRs 0176 and 0177, and
`docs/architecture/pattern-model.md`.
