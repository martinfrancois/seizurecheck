# Proposal

## Why

[Stripes whose light stripes get darker and lighter in place](https://github.com/martinfrancois/seizurecheck/issues/149)
are stationary in every tile: no pixel changes polarity and no end of a stripe moves. Stripes
over 30.6% of the frame whose light stripes go from about 200 to about 109 cd/m2 and back three
times a second pass, where the texts put stripes that flash at the limit of 25%.

## What Changes

- Each pattern pixel follows the level of its own stripe, the mean luminance of the stripe's
  samples without the one at each end, while it keeps that stripe. A step of the level by the
  critical difference one way and then the other within 0.5 s counts toward the tile's flashing
  share with the pixels that return after an absence, and such a tile marks a turn for the
  pixels whose stripes end in it.
- The issue's scenes are changing in whole, and so are stripes that pulse in opposite phase or
  while they drift. A fade, a cut to another pattern, a drift of stripes of two levels, one step
  and slow drifts of narrow stripes with soft edges pass. No still, encoded or drawn, and no
  attack scene changes its verdict.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 23 to 24, and that of
  the NHK/JBA guideline from 22 to 23.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: stripes whose level steps one way and back within half a second pulse.

## Impact

`crates/seizurecheck-core/src/pattern/level.rs`, `motion.rs` and `detector.rs`, the analysis
versions of the four rule sets with a pattern rule and the results pinned with them, ADR 0167
and ADR 0226, `docs/architecture/pattern-model.md`, `docs/what-a-pass-does-not-cover.md`, the
smoke report digest, and the real-footage results.
