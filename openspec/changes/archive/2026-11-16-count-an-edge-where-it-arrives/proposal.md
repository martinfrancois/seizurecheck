# Proposal

## Why

[Coarse stripes in level bands that jump opposite ways](https://github.com/martinfrancois/seizurecheck/issues/158)
pass: upright stripes with a period of 120 pixels over 30.6% of the frame, in bands of 24 or 48
rows, every other band jumping a pixel forward and the bands between a pixel back once a second,
are not changing, or only in a third of the pattern. While the bands are apart, the two pixels
between the edges of neighbouring bands form level stripes down the columns, so the pixel each
edge leaves turns from the rows to the columns and no longer counts the move. Only the move back
counts, and no tile sees a turn.

## What Changes

- A move of an edge also counts at the pixel the edge arrives at, when the pixel it left is a
  pattern pixel in both frames, found along the line's direction before and at right angles to
  it now. A move still counts once.
- The 16 scenes of the issue fail. No encoded still of the 250 and no drawn still of the 72
  under noise changes, and of the attack scenes only the two of the issue change.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 17 to 18, and that of
  the NHK/JBA guideline from 15 to 16.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: parts of a pattern that jump opposite ways are changing.

## Impact

`crates/seizurecheck-core/src/pattern/motion.rs`, the analysis versions of the four rule sets with a
pattern rule and the results pinned with them, ADR 0167 and ADR 0218,
`docs/architecture/pattern-model.md`, `docs/what-a-pass-does-not-cover.md`, the smoke report
digest, and the real-footage results.
