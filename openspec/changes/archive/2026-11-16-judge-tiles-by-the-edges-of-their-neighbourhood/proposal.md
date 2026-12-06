# Proposal

## Why

Six issues show patterns that change and still pass, because the motion stage calls a tile
changing only on flips or on stripe moves both ways within 0.5 s:

- [still stripes with soft edges flow under noise](https://github.com/martinfrancois/seizurecheck/issues/130),
  and a flowing pattern counts toward no limit;
- [stripes at 45 degrees that oscillate by under 0.71 pixels](https://github.com/martinfrancois/seizurecheck/issues/132)
  lose part of their changing area;
- [a pattern that oscillates about once a second by under a pixel](https://github.com/martinfrancois/seizurecheck/issues/137)
  is stationary, because the move one way and the move back never fall into one window;
- [stripes that change width in place](https://github.com/martinfrancois/seizurecheck/issues/138)
  count as noise between their edges;
- [a pixel more than 255 samples from its stripe's end](https://github.com/martinfrancois/seizurecheck/issues/139)
  misses that end's moves;
- [a coarse pattern that zooms in and out once a second](https://github.com/martinfrancois/seizurecheck/issues/144)
  is stationary.

A seventh was found on the way:
[a still pattern whose light stripes pulse in place](https://github.com/martinfrancois/seizurecheck/issues/149)
moves no edge and flips no pixel. This change leaves it open: reading the level of the stripes
was built and taken out, because it failed still patterns that fade in and out, and ADR 0167
has the scenes.

Turning the test around, so that a tile is changing unless it is shown still, fails ordinary
still patterns: 33 of 150 encoded still patterns between 25% and 40% of the frame. ADR 0180
records that. This change adds evidence of change that noise does not produce. It costs still
patterns too, 20 of the same 150, and ADR 0167 says which and why.

## What Changes

- A pixel that was the first or the last of its stripe and no longer is counts a move of the
  edge there.
- The rising edges of a tile and its eight neighbours agree on a way when those that moved one
  way outnumber the others by more than three standard deviations of chance, and so do the
  falling ones, and the edges of the tile alone where the neighbourhood does not agree. A tile
  remembers the way while it holds a pattern pixel, without a time limit. Agreeing the other way
  is a turn.
- A tile is changing when at least half of its pattern pixels have an end of their stripe in a
  tile that turned within 0.5 s.
- A tile that flows by its flips is changing unless at least half of its pattern pixels have an
  end of their stripe in a tile whose edges, rising and falling together and added up over the
  window of 0.5 s, went one way: they agree, and at most a quarter as many moved against the way
  as with it.
- A stationary tile is changing when at least half of its pattern pixels have no end of their
  stripe nearer than 255 samples.
- Every pattern failure under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
  names the rule as the interpretation
  `a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn`, whose lenient reading needs a
  second pattern check.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 10 to 11, and that of
  the NHK/JBA guideline from 8 to 9.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: motion sorts each tile by the way the edges of its neighbourhood moved, as
  well as by its flips and stripe moves.

## Impact

`crates/seizurecheck-core/src/pattern/motion.rs`, `scan.rs` and `detector.rs`, the analysis versions
of the four rule sets with a pattern rule and the results pinned with them, the interpretation in
`crates/seizurecheck-core/src/rule_set/interpretation.rs` and the table of ADR 0165, ADR 0167 and
ADR 0180, `docs/architecture/pattern-model.md`, the smoke report digest, and the real-footage
results.
