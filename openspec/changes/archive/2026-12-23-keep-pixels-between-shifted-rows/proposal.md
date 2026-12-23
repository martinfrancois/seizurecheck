## Why

Upright stripes whose single rows go a pixel opposite ways passed when each move took four
frames or when the rows jumped once at frame 30, while bands of 8 rows failed at the same
timings (issue 312). At each edge the pixels between the two places of the rows alternate light
and dark down the column. That chain, 2 pixels a period and finer than the band, took the
primary place from the stripes along the row, so a fifth of the stripes left the pattern and the
changing area fell under the limit. martinfrancois decided on 2026-12-01 that single rows fail
as bands of 8 rows do.

## What Changes

- A pixel with one strong chain inside the band and one finer than it, along rows and columns,
  returns to the stripes inside the band where its tile is a pattern tile and the picture around
  it shows the light and the dark stripes without such pixels.
- Single rows that go a pixel opposite ways fail at every timing under ITU-R, Ofcom, ISO and
  NHK/JBA. Dots half a pitch apart, rows half a period apart, and gratings finer than the band at
  a slant stay as they were.
- The analysis versions of ITU-R, Ofcom and ISO go from 4 to 5 and that of NHK/JBA from 5 to 6.
- The known limit in `docs/what-a-pass-does-not-cover.md` and the pattern model shrinks to
  stripes 2 pixels wide or less.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a requirement says when such pixels return, and the scenario of lines that
  go a pixel opposite ways covers single rows at every timing.

## Impact

`crates/seizurecheck-core/src/pattern/frame_map.rs`, the rule sets' analysis versions, the
pattern model, `docs/what-a-pass-does-not-cover.md`, ADR 0095 and `docs/README.md`.
