# Proposal

## Why

A pattern just over an area limit can pass, depending on where its far edge falls against the
tiles of the frame map. A tile that holds only the last one, two or three lines of a pattern
fails the coherence test, because the last line has no stripe beyond it, and its pixels do not
count toward the area. Upright stripes over 650 x 798 pixels of a 1920 x 1080 frame, 25.01%,
reversing in contrast, pass under all four rule sets with a pattern rule, although the texts
fail a changing pattern over 25%. The loss is up to 0.278% of a 1920 x 1080 frame for upright
stripes and up to 0.567% for fine slanted ones.

Issue:
[A pattern just over the area limit passes when its edge row of tiles holds only a few of its rows](https://github.com/martinfrancois/seizurecheck/issues/90).

## What Changes

- A tile that fails the coherence test, is not two-directional, and passes it as one block with
  a neighbour that passed both tile tests is the edge of that neighbour's pattern; of several
  such neighbours, the one that most of its pixels continue from. Its pixels count toward that
  pattern and nothing else, and it joins no other tile.
- The pixels of such a tile are no longer counted among those the coherence test dropped, which
  the warning for an uncounted pattern reports.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 6 to 7, and that of
  the NHK/JBA guideline from 4 to 5.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a new requirement that a pattern's area does not depend on its position
  against the tiles.

## Impact

`crates/seizurecheck-core/src/pattern/frame_map.rs`, `area.rs` and `detector.rs`, the analysis
versions of the four rule sets with a pattern rule and the results pinned with them, ADR 0175,
and `docs/architecture/pattern-model.md`.
