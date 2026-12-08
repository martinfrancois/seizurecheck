## Context

The core's `StatedViewingCondition` held three whole millimetres, and `ViewingCondition::window`
and the pattern band divided frame pixels by them. clap read `--screen-mm` and
`--viewing-distance-mm` with its own `requires` for the pair.

## Goals / Non-Goals

**Goals:** the units of issue 577 with decimals; a diagonal; integer window arithmetic as before;
the same windows and bands for a screen stated in whole millimetres; messages with an example.

**Non-Goals:** a shape option for a diagonal; the size at which a web page shows a file (issue
404); the memory option (issue 581), which can reuse the parser later.

## Decisions

- `Length` in the core: a whole number of micrometres and the `LengthUnit` it was given in, so
  the report can write it back as given. `Screen` is `Diagonal(Length)` or
  `Picture { width, height }`. `ViewingCondition::stated(Screen, Length)` checks that every length
  is above 0 and at most 1 km.
- `StatedViewingCondition::picture(frame_width, frame_height)` gives the picture in micrometres:
  a stated width and height as they are, a diagonal in the frame's shape rounded up with
  `u128::isqrt`. The window code and the pattern band read the picture from it, so both use one
  definition.
- `Ratio::larger` takes the picture in micrometres as 64 bits and compares in 128, as the window
  sizes are worked out, so it needs no bound of its own on its arguments.
- The pattern band turns micrometres into millimetres by a float division by 1000, exact for
  whole millimetres, so the band of a screen in whole millimetres is the same float as before.
- `crates/seizurecheck-cli/src/quantity.rs` reads a value: numbers joined by `x`, then the unit.
  A `Form` names an option's units and examples, so a later option, such as `--memory`, adds a
  `Form` and a function. Decimals are read as digits and places, and a length is the digits
  times the unit's micrometres divided by 10 to the places, which must be whole.
- The pair is checked after clap, in `arguments::viewing_condition`, so its message can name the
  other option with an example; clap's `requires` prints only the missing option's name.
- The report keeps the given values as text and the millimetres as numbers. The summary's and the
  HTML report's words come from one function, `brief::stated`.

## Risks / Trade-offs

- [A diagonal is lenient for patterns at the coarse end when the screen's shape differs from the
  video's] → the limits page has a row, `--help` and `docs/reading-the-output.md` say to state
  the width and height for the exact picture, and issue 617 is to close it.
- [Scripts with the old options stop working] → allowed before 1.0.0 (ADR 0357).
