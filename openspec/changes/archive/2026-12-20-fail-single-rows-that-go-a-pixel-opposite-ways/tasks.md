# Tasks

## 1. Tests first

- [x] 1.1 `tests/pattern/oscillation.rs`: single rows that go a pixel opposite ways in four frames
      or in one jump at frame 30 join `lines_that_go_a_pixel_opposite_ways_are_changing`, and the
      test that pinned their passes goes
- [x] 1.2 `tests/pattern/oscillation.rs`: single rows half a period apart that go a pixel
      together pass
- [x] 1.3 `tests/pattern/oscillation.rs`: a slanted grating finer than the band that jumps
      passes
- [x] 1.4 Unit tests in `pattern/frame_map.rs` for `primary_of`, the compact ranks, the
      direction-by-direction map and the zero-pair rules

## 2. Implementation

- [x] 2.1 `one_yields`, `primary_of`, `compact_primary`, `compact_ranks` and
      `compact_primary_in_band`, used by every way of building the
      frame map and by the fine-pixel helpers of `scan.rs`
- [x] 2.2 `read_pixel` keeps `YIELDED`, and `write_map_pixel` asks the compact samples
- [x] 2.3 The analysis versions of ITU-R, Ofcom, ISO and NHK/JBA

## 3. Records

- [x] 3.1 ADR 0451, the notes in ADR 0095 and ADR 0326, `docs/README.md`, the pattern model and
      `docs/what-a-pass-does-not-cover.md`
