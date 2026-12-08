## Context

`ViewingCondition::window` sized every window under a stated viewing condition from one constant,
the side of the square of the 10 degree circle, and `pixels_of_angle` took 0.1 degree from the
circle's diameter. The rule set gave only its window in CSS pixels for the default.

## Goals / Non-Goals

**Goals:** each rule set names its own field on a stated screen; integer arithmetic as before; no
change under the default viewing condition.

**Non-Goals:** a round window or a second window search (issue 612); a change to the summary's
hint "set yours (example)", whose words are martinfrancois's (ADR 0362).

## Decisions

- `Region::Window` carries a `StatedField`: width and height per unit of viewing distance, in
  units of 10^-12. WCAG's is `KNOWN_DISPLAY_FIELD` (0.1745 by 0.1309), the Trace proposal's
  `SQUARE_OF_A_TEN_DEGREE_CIRCLE` in `viewing_condition.rs`. Putting the field next to the CSS
  size keeps each rule set's two sizings in one place.
- `FinePatternTest` carries the width of a 10 degree field per unit of distance beside the width
  in CSS pixels, so the fine pattern test names its angle's source and does not read the window,
  whose width is not 10 degrees for the Trace square.
- `ViewingCondition::default_window` serves the balance boxes, which scale like a default window
  and never depend on the screen.

## Risks / Trade-offs

- [A full-height column of 105 to 117 pixels on the screen above failed WCAG under the square and
  passes under the rectangle] → it is W3C's own method for the case; the limits page names the
  column against a 10 degree circle (93 pixels), a test pins the boundary, and issue 612 is to
  evaluate the circle.
- [The two rule sets measure different shapes on a stated screen] → each follows its own text,
  ADR 0017.
