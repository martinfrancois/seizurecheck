# Tasks

## 1. Tests first

- [x] 1.1 `tests/pattern/oscillation.rs`: single rows that go a pixel opposite ways in four frames
      or in one jump at frame 30 join `lines_that_go_a_pixel_opposite_ways_are_changing`, with
      stripes as wide as a tile, and the test that pinned their passes goes
- [x] 1.2 `tests/pattern/oscillation.rs`: thin stripes, upright and level, fail
- [x] 1.3 `tests/pattern/oscillation.rs`: dots half a pitch apart, single rows half a period apart
      and a slanted grating finer than the band pass
- [x] 1.4 `pattern/frame_map.rs`: the test that compares the ways the map is built covers frames
      whose masked pixels return and frames whose masked pixels stay out

## 2. Implementation

- [x] 2.1 `Masked`, `Shown` and `masked_count` in the two exact builders
- [x] 2.2 The presence bits, the two emitters and the copy of the first stage's map
- [x] 2.3 The analysis versions of ITU-R, Ofcom, ISO and NHK/JBA

## 3. Records

- [x] 3.1 ADR 0451, the notes in ADR 0095 and ADR 0292, `docs/README.md`, the pattern model and
      `docs/what-a-pass-does-not-cover.md`
