---
status: accepted
date: 2026-12-08
decision-makers: ["implementing coding agent, on [issue 403, stating the screen and distance doubles the WCAG flash-area limit](https://github.com/martinfrancois/seizurecheck/issues/403), whose corrected fix of 2026-12-03 names the rectangle of technique G176"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# WCAG gets the known-display rectangle of technique G176 on a stated screen

Narrowed by [ADR 0444](0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md): each side
of a window is rounded up, not down, and the limit is a share of the field's own area.

Narrowed by [ADR 0445](0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md):
on a stated screen WCAG also measures a rectangle as tall as the 10 degree circle and of its
area, standing up, and a frame fails when it fails in either window.

## Context and Problem Statement

[ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md) gave both
rule sets with a window the same field on a stated screen: the square with the area of a 10
degree circle, `sqrt(pi) * tan(5 degrees)` times the viewing distance a side. For the Trace
Center 2024 proposal that is its own sizing of the field. WCAG sizes its field in two ways. Note 1
of its definition of the thresholds and Formula 1 of technique G176 use a block of 341 by 256
pixels for web content on an unknown screen. Formula 2 of G176, for a display of known size seen
from a known distance, uses a rectangle 10 degrees wide and 7.5 degrees high: the viewing
distance times 0.1745 by the viewing distance times 0.1309, with a quarter of its area as the
limit.

The square and the rectangle differ in shape and by 5% in area. On a 1920 by 1080 frame on a
screen of 508 by 286 mm, 96 pixels per inch, seen from 711 mm, the square is 416 by 416 pixels
(limit 43,264) and the rectangle 468 by 351 (limit 41,067). A white band across the whole width of
a black frame, flashing 5 times a second, passed WCAG on that stated screen from 88 to 104 rows,
while G176 fails it from 88 rows and the default viewing condition from 65
([issue 403](https://github.com/martinfrancois/seizurecheck/issues/403)). Which field does WCAG
get on a stated screen, and what is 0.1 degree there for the fine pattern test of
[ADR 0055](0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md)?

## Decision Drivers

* A stated screen is a display of known size and distance, the case G176's Formula 2 is written
  for.
* A missed hazard is worse than a false rejection.
* Each rule set keeps its own text ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).
* Window sizes come from integer arithmetic, the same on every platform.

## Considered Options

* WCAG gets the rectangle of G176's Formula 2, the Trace proposal keeps the square
* Both keep the square of the 10 degree circle
* WCAG gets the 341 by 256 block, scaled through 0.0213 degrees per CSS pixel
* WCAG gets the rectangle in both orientations, or a circle of 10 degrees

## Decision Outcome

Chosen option: "WCAG gets the rectangle of G176's Formula 2, the Trace proposal keeps the square",
because it is W3C's own sufficient method for a display of known size and distance, it fails the
bands from 88 rows that the square passed, and its limit for a compact area, 41,067 pixels on the
screen above, is below the square's 43,264.

How it works:

- Under WCAG and a stated viewing condition the window is `floor(0.1745 * d * s)` by
  `floor(0.1309 * d * s)` pixels, at least 1 each, with `d` the viewing distance and `s` the
  pixels of the frame per millimetre of the screen as ADR 0070 defines it. The two factors are
  G176's own: 10 and 7.5 degrees in radians, rounded to four places. Both lie below the extent
  of those angles on a flat screen seen head-on, `2 * tan(5 degrees)` = 0.17498 and
  `2 * tan(3.75 degrees)` = 0.13109 times the distance, so the window is never larger than the
  field, except where the field is under one pixel.
- The rectangle stays 10 degrees wide and 7.5 high on a portrait frame or screen: it is the
  viewer's field, and the viewer looks at the screen upright.
- 0.1 degree on a stated screen is a hundredth of the rectangle's width, `0.001745 * d`, a
  hair below the tangent of 0.1 degree. ADR 0070 took a hundredth of the circle's diameter,
  `0.0017498 * d`, which is 0.25% above it, so a square slightly larger than 0.1 degree could
  count as fine. On the 23-inch screen of ADR 0070 both give a block of 5 pixels and a balance
  box of 9.
- The factors are stored as whole numbers of 10^-12 of the distance, as ADR 0070 stores its
  constants, in `KNOWN_DISPLAY_FIELD` of `crates/seizurecheck-core/src/rule_set/wcag_2_3_1.rs`.
  The Trace rule set names `SQUARE_OF_A_TEN_DEGREE_CIRCLE` of
  `crates/seizurecheck-core/src/viewing_condition.rs`.
- A WCAG verdict under a stated viewing condition lists the interpretation
  `ten-degree-field-as-the-known-display-rectangle`. A Trace verdict keeps
  `ten-degree-field-as-a-square`.

The Trace proposal keeps the square for three reasons. Its own text derives its window of 416 by
416 CSS pixels as the square with the area of a 10 degree circle at 0.0213 degrees per pixel, and
its case for a known screen names the same 10 degree field. G176 is a technique for WCAG, not
part of the proposal (ADR 0017). And on the proposal's own screen the stated square is the
default window, so a full-width band fails Trace from 104 rows whether the screen is stated or
not: the doubling of issue 403 does not happen there.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1a, the text's own method for the case: G176 Formula 2 for WCAG, the proposal's derivation for
Trace.

### Consequences

* Good, because on the screen above a full-width flashing band fails WCAG from 88 rows, where the
  square passed it up to 104 rows, and a compact area fails above 41,067 pixels instead of 43,264.
* Good, because the stated verdict follows W3C's method for a known display, factors included.
* Bad, because a column over the whole height of the frame now fails WCAG on that screen from
  118 columns, where the square failed it from 105. A circle of 10 degrees, 470 pixels across
  there, holds a quarter of its area in a column of 93. Columns of 93 to 117 pixels pass a stated
  WCAG run, and columns of 93 to 103 a Trace run, stated or not. The row "The 10 degree field on
  a stated screen" of [What a pass does not cover](../what-a-pass-does-not-cover.md) names it,
  and [issue 612](https://github.com/martinfrancois/seizurecheck/issues/612) is to evaluate the
  field as a circle.
* Bad, because the two rule sets with a window now measure different shapes on a stated screen.
* Neutral, because a stated screen can still give WCAG a larger window than the default: 2.5
  times the area for a 14-inch laptop at 50 cm, 4.1 times for a 55-inch television at 2.5 m and
  6.5 times for a phone at 30 cm (the screens under "More Information"). The window gets smaller
  as the viewer comes closer or the screen gets larger. G176 gives the block of Formula 1 for web
  content, whose screens are unknown, so `docs/reading-the-output.md` and `seizurecheck --help` tell web authors to use the default
  and to state a screen only for a known display, from the closest distance a viewer can be.

### Confirmation

`crates/seizurecheck-core/tests/flash/stated_viewing.rs` holds the windows of 468 by 351 and 416
by 416 pixels on the screens of 508 and 509 by 286 mm seen from 711 mm, 41,067 flashing pixels as
a WCAG pass and 41,068 as a fail, full-width bands of 87 and 88 rows, full-height columns of 117
and 118, Trace's bands of 103 and 104 rows, a square metre seen from two and four metres, a field larger
than the frame, and a checkerboard of 5 pixels that is not fine from 2,860 mm on a screen of one
pixel per millimetre, where a hundredth of the circle's diameter would make it fine.
`a_96_row_band_fails_wcag_on_a_stated_96_ppi_screen`, `an_84_row_band_passes_wcag_on_a_stated_96_ppi_screen`
and their twins on the default display in `crates/seizurecheck-cli/tests/reports.rs` run the bands of
issue 403 through the command. The expected sizes were worked out in exact rational arithmetic outside the
code base.

## Pros and Cons of the Options

### WCAG gets the rectangle of G176's Formula 2, the Trace proposal keeps the square

On a stated screen WCAG measures a rectangle 0.1745 by 0.1309 times the viewing distance, the
Trace proposal the square of ADR 0070.

* Good, because each rule set follows its own text for a known screen.
* Good, because the WCAG window has about the 4:3 shape of WCAG's own block of 341 by 256, so
  stating the reference display changes its size and hardly its shape.
* Bad, because a narrow column through the middle of a 10 degree circle can pass, as above.

### Both keep the square of the 10 degree circle

What ADR 0070 decided.

* Good, because one shape serves both rule sets.
* Bad, because full-width bands of 88 to 104 rows pass WCAG on the screen above, which G176's
  method for that screen fails.

### WCAG gets the 341 by 256 block, scaled through 0.0213 degrees per CSS pixel

The issue's first proposal: count how many CSS pixels of 0.0213 degrees the stated screen gives
per frame pixel and scale WCAG's block by it, so the reference display gets the default window.

* Good, because the same display gives the same verdict stated or not.
* Bad, because the block is 7.3 by 5.5 degrees, about half of a 10 degree field. W3C uses it for
  unknown screens and calls the case of a known display by another formula, so the block would
  halve W3C's own limit for a known display.

### WCAG gets the rectangle in both orientations, or a circle of 10 degrees

The window search runs twice, with the rectangle lying and standing, or once over a round
window, and the larger flash area decides.

* Good, because a narrow column then fails from 88 or 93 pixels, as a narrow band does.
* Bad, because every part of the analysis and the report holds one rectangular window per rule
  set: the area limit, the red cohorts, the joined failures, the display focus and the reports.
  Issue 612 holds that work.
* Bad, because no WCAG text measures the field standing up, and a round window has no text at all
  besides the 10 degrees themselves.

## More Information

- Technique G176, "Keeping the flashing area small enough", Formula 1 and Formula 2, in the
  [WCAG 2.2 techniques](https://www.w3.org/WAI/WCAG22/Techniques/general/G176). Formula 2 notes
  that its rectangle covers 75 square degrees against 78.5 for the circle. Its example is a
  display in an entrance lounge, sized from the closest distance a person can stand from it.
- Window sizes for a 1920 by 1080 video shown as large as the screen allows, under the
  rectangle: a 27-inch
  monitor of 598 by 336 mm at 700 mm, 392 by 294 pixels; a 14-inch laptop of 310 by 174 mm at
  500 mm, 541 by 406; a 55-inch television of 1218 by 685 mm at 2,500 mm, 687 by 515; a 6.1-inch
  phone held sideways, 141 by 65 mm, at 300 mm, 869 by 652. The default block is 341 by 256. A
  27-inch monitor gives a smaller window than the default from 608 mm or closer.
- Narrows [ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md),
  whose square now holds for the Trace proposal only and whose 0.1 degree is replaced, and
  [ADR 0049](0049-flash-area-windows-scale-with-the-frame.md), whose stated square holds for the
  Trace proposal only.
