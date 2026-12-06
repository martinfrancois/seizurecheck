# Proposal

## Why

[Slanted stripes that move by half a pixel, and slow moves](https://github.com/martinfrancois/seizurecheck/issues/137)
pass over more than a quarter of the frame: the motion stage reads a turn from the edges that
moved in one frame, and half a pixel across slanted stripes, or a few pixels every few seconds,
moves too few in any frame to agree on a way. Stripes of 20 pixels at 30 degrees that move half
a pixel each way once a second are changing in 58% of their area, and stripes of 120 pixels at
30 degrees that move 5 pixels each way once in 15 seconds in none of it.

## What Changes

- A tile also turns when its edges went one way over the window of 0.5 s, by the test a flowing
  tile passes, and later the other way over it, unless the edges of one frame turned to that way
  along that direction and the pixels still read that turn.
- Of the open scenes of the issue all are changing in whole but stripes of 120 pixels at 45
  degrees that move by half a pixel each way every 2 or 3 seconds. No encoded still of the 250,
  no drawn still of the 72 under noise and no drift changes its verdict.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 19 to 20, and that of
  the NHK/JBA guideline from 17 to 18.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: slanted stripes that move too few edges in a frame are changing.

## Impact

`crates/seizurecheck-core/src/pattern/motion.rs`, the analysis versions of the four rule sets with a
pattern rule and the results pinned with them, ADR 0167 and ADR 0220,
`docs/architecture/pattern-model.md`, `docs/what-a-pass-does-not-cover.md`, the smoke report
digest, and the real-footage results.
