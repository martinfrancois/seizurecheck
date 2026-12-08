## Why

A stated viewing condition took the screen's picture width and height and the viewing distance in
whole millimetres, `--screen-mm 509x286 --viewing-distance-mm 711`. Most people know their screen
by its diagonal in inches and their distance roughly in centimetres, so they had to work out two
numbers before they could state a screen
([issue 577](https://github.com/martinfrancois/seizurecheck/issues/577)). martinfrancois decided
on 2026-12-07 that both values carry their unit (`mm`, `cm`, `m`, `in`), with decimals, the unit
required and one parser.

## What Changes

- `--screen SIZE` takes a diagonal, such as `27in`, or the picture's width and height, such as
  `509x286mm` or `50.9x28.6cm`. `--distance LENGTH` takes one length, such as `70cm`.
- A diagonal is taken in the video's own shape, the largest picture a screen of that diagonal
  shows, which gives the smallest flash windows.
- Lengths are held in whole micrometres, from 1 micrometre to 1 kilometre.
- A value without a unit, with an unknown unit, a unit after each number, a comma, 0, a value
  finer than a micrometre or longer than a kilometre is refused with a message and an example.
  Either option without the other is refused with a message that names the other.
- The summary gives each value as given and, where it was given in another unit or as a
  diagonal, in millimetres. Its hint reads "set yours (example): --screen 23in --distance 71cm".
- The JSON report's stated `viewing_condition` holds `screen` and `distance` as given and
  `screen_diagonal_mm`, `screen_width_mm`, `screen_height_mm` and `viewing_distance_mm`.
- **BREAKING**: `--screen-mm` and `--viewing-distance-mm` are removed with no alias (ADR 0357).
- Nothing changes under the default viewing condition: no verdict, pinned digest or recorded
  real-footage result moves.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the options that state a viewing condition, their refusals and the summary.
- `viewing-condition`: a stated screen can be a diagonal, and lengths are micrometres.
- `report`: what a stated viewing condition records.
- `flash-analysis`: window sizes come from whole micrometres.

## Impact

`crates/seizurecheck-core` (viewing condition, pattern band), `crates/seizurecheck-cli`
(arguments, a new `quantity` module, mapping, summary), `crates/seizurecheck-report` (model,
schema, brief and HTML words), ADR 0369 with notes in ADR 0070, ADR 0106 and ADR 0362,
`CONTEXT.md`, the README, `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md` and
the demo recordings.
