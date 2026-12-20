## Why

`--screen 27in` takes the picture to have the video's own shape at that diagonal, the largest
picture any screen of that diagonal shows (ADR 0369). For the pattern rules that is strict at the
fine end of the band of stripe periods and lenient at the coarse end. A vertical 1080 by 1920
video stated as `--screen 27in --distance 70cm` passed still stripes of 96 to 170 pixels a pair
that a 27-inch 16:9 monitor from 70 cm shows inside the band
([issue 617](https://github.com/martinfrancois/seizurecheck/issues/617)).

## What Changes

- For a screen stated by its diagonal, the coarse end of the pattern band comes from the video on
  a 16:9 screen of that diagonal turned the other way: upright for a landscape or square video,
  lying for a vertical one. The fine end and the flash windows stay on the picture of the video's
  own shape. A screen stated by its width and height keeps one band.
- A result under a diagonal lists the interpretation `pattern-coarse-end-on-a-16-9-screen`.
- **BREAKING** The JSON field `cycles_per_degree_from_farthest` of a stripe period becomes
  `cycles_per_degree_at_coarse_end`: the figure where the coarse end of the band is taken, from
  the farthest default distance or on the 16:9 screen of a diagonal. The HTML report names the two
  pictures of a diagonal. `schema_version` goes from 1.0 to 2.0.
- The analysis versions of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA go up. Without a
  diagonal no verdict changes, and the pinned result digests of the Trace media hold.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: the coarse end of the band for a screen stated by its diagonal, and the
  second figure of a stripe period.
- `report`: the renamed field and `schema_version` 2.0, the words for a diagonal and the refusal
  of periods that do not fit the viewing condition.

## Impact

`crates/seizurecheck-core` (viewing condition, pattern band, stripe period, interpretation,
analysis versions), `crates/seizurecheck-cli` (mapping), `crates/seizurecheck-report` (model,
schema, HTML words), ADR 0442 with a note in ADR 0369, ADR 0165's table, `docs/README.md`, the
architecture pages and `docs/what-a-pass-does-not-cover.md`.
