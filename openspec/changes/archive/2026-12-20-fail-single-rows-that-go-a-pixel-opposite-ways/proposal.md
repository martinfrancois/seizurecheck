## Why

Upright stripes whose single rows go a pixel opposite ways passed when each move took four
frames or when the rows jumped once at frame 30, while bands of 8 rows failed at the same
timings (issue 312). At each edge the pixels between the two places of the rows alternate light
and dark down the column. That chain, 2 pixels a period and finer than the band, took the
primary place from the stripes along the row, so a fifth of the stripes left the pattern and the
changing area fell under the limit. martinfrancois decided on 2026-12-01 that single rows fail
as bands of 8 rows do.

## What Changes

- Where the chain along rows and the one along columns are both strong, one lies inside the band
  and the other is finer than it and under 3 pixels, the one inside the band gives the pixel its
  primary direction, and a diagonal takes the place from it only with a period finer than the
  band.
- Single rows that go a pixel opposite ways fail at every timing under ITU-R, Ofcom, ISO and
  NHK/JBA. Rows half a period apart, and gratings finer than the band at a slant, stay out of
  the pattern.
- The analysis versions of ITU-R, Ofcom and ISO go from 3 to 4 and that of NHK/JBA from 4 to 5.
- The known limit leaves `docs/what-a-pass-does-not-cover.md` and the pattern model.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a requirement says which chain gives a pixel its primary direction when
  one of rows and columns is finer than the band, and the scenario of lines that go a pixel
  opposite ways covers single rows at every timing.

## Impact

`crates/seizurecheck-core/src/pattern/frame_map.rs` and `scan.rs`, the rule sets' analysis
versions, the pattern model, `docs/what-a-pass-does-not-cover.md`, ADR 0095, ADR 0326 and
`docs/README.md`.
