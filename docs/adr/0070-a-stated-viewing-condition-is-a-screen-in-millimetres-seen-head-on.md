---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A stated viewing condition is a screen in millimetres seen head-on

Narrowed by [ADR 0444](0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md): each side
of a window is rounded up, not down, and the limit is a share of the field's own area.

Narrowed by [ADR 0445](0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md):
on a stated screen the Trace proposal also measures a rectangle as tall as the 10 degree circle
and of its area, standing up and lying down, and a frame fails when it fails in any of its
windows.

Narrowed by [ADR 0367](0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md):
on a stated screen WCAG measures the 10 by 7.5 degree rectangle of technique G176 and takes 0.1
degree as a hundredth of its width; the square of the circle holds for the Trace proposal only.

Narrowed by [ADR 0369](0369-a-screen-and-a-distance-are-stated-with-their-units.md): the screen
and the distance are stated with their units, to the micrometre, and a screen can be stated by
its diagonal, taken in the video's own shape.

Narrowed by [ADR 0590](0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md):
the distance can be a range. Patterns are then checked from every distance in it, and the windows
of the flash check are measured from its two ends.

## Context and Problem Statement

martinfrancois decided that a user can state the screen size and the viewing distance, and that
seizurecheck then computes the real 10 degree field
([ADR 0021](0021-viewing-condition-default-with-override.md)).
[ADR 0049](0049-flash-area-windows-scale-with-the-frame.md) made that field a square with the
pixel area of a 10 degree circle. Neither record says in which form the screen is stated, how a
frame lies on it, how large a 10 degree circle is on a flat screen, or what 0.1 degree is for
WCAG's fine pattern test ([ADR 0055](0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md))
on a stated screen. The window size decides verdicts, so it must come out of integer arithmetic.
What exactly does a caller state, and how does a window size follow from it?

## Decision Drivers

* The same input must give the same window on every platform.
* A caller should state what a person can measure with a ruler.
* The 23 inch screen at 71.1 cm of the Trace Center 2024 proposal should give the proposal's own
  window.
* Where the geometry leaves a choice, the smaller field applies, because it is the stricter one.

## Considered Options

* Width, height and distance in millimetres, the circle of a head-on view, a square of equal area
* Degrees per pixel
* A screen diagonal in inches and a distance
* The solid angle of the field on the screen

## Decision Outcome

Chosen option: "Width, height and distance in millimetres, the circle of a head-on view, a square
of equal area", because it takes three lengths a person can measure, needs two constants and no
floating-point arithmetic, and reproduces the proposal's window.

How it works:

- A stated viewing condition is the width and the height of the screen's picture area and the
  distance from the viewer's eyes to the screen, in whole millimetres, each above 0.
- The video fills the screen as far as its shape allows. With a frame of `W` by `H` pixels on a
  screen of `w` by `h` millimetres, a millimetre holds `s = max(W / w, H / h)` pixels. This is the
  rule of the default viewing condition with millimetres in place of CSS pixels. A caller who
  shows the video smaller than the screen states the size of the picture.
- A viewer who looks at the screen head-on from the distance `d` sees a 10 degree cone as a
  circle with the diameter `2 * tan(5 degrees) * d`.
- The window is the square with the area of that circle. Its side is
  `floor(sqrt(pi) * tan(5 degrees) * d * s)` pixels, at least 1. Both rule sets with a window use
  this square.
- Under WCAG, 0.1 degree is a hundredth of the circle's diameter. The block of the fine pattern
  test is that length rounded up to pixels, and the balance box is twice that length rounded
  down, at least 2.
- The two constants are stored as whole numbers of 10^-12: `2 * tan(5 degrees)` as
  174,977,327,052 and `sqrt(pi) * tan(5 degrees)` as 155,069,618,577. Products are formed in 128
  bits and divided once.
- A verdict under a stated viewing condition lists the interpretation
  `ten-degree-field-as-a-square`, and the result carries the stated values and the window in
  pixels per rule set.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1a for the square of equal area, which ADR 0049 took from the Trace proposal. The head-on circle
is geometry, and among the places a viewer can look at it gives the smallest field, the stricter
reading.

### Consequences

* Good, because a screen of 509 by 286 mm seen from 711 mm gives a window of 416 pixels on a
  1920 by 1080 frame, the window the proposal derives for that screen.
* Good, because no floating-point value takes part in a window size.
* Good, because the same film gets the same verdict at any decode size: the window scales with
  the frame.
* Bad, because whole millimetres are coarse for a phone. A height of 62 mm is known to within
  0.8%, and the window side with it.
* Bad, because a viewer who looks at the edge of a wide screen sees a larger field there than the
  head-on circle. The window is the strict end.
* Neutral, because a window can come out larger than the frame. It is then clipped to the frame
  and the limit stays a quarter of the whole square, as ADR 0049 says.
* Neutral, because WCAG's rectangle of 341 by 256 pixels is not used under a stated viewing
  condition. WCAG then measures the same square as the Trace proposal and keeps its own
  comparison, more than 25%.

### Confirmation

`crates/seizurecheck-core/tests/flash/stated_viewing.rs` holds a quarter of the window, one pixel
less and one pixel more for the screen above, for a screen of one metre by one metre seen from
two metres (310 pixels) and for a field larger than the frame. Its expected sizes were worked out
in 60-digit decimal arithmetic outside the code base. The same file tests that squares of 4
pixels are a fine pattern on the first screen and not under the default viewing condition.

## Pros and Cons of the Options

### Width, height and distance in millimetres, the circle of a head-on view, a square of equal area

The caller gives three whole numbers of millimetres. The side of the window is the viewing
distance times `sqrt(pi) * tan(5 degrees)`, in pixels of the frame as the screen shows it.

* Good, because each value can be measured or read from a data sheet.
* Good, because the tangent is exact for a flat screen.
* Bad, because millimetres round a small screen by up to 1%.

### Degrees per pixel

The caller gives the angle one pixel covers, as the Trace proposal does with 0.0213 degrees per
CSS pixel. The circle is 10 degrees divided by that angle across.

* Good, because it is one number, and the proposal's own.
* Bad, because the caller has to compute it from the screen and the distance first.
* Bad, because the angle of a pixel is not constant across a flat screen, and a fraction of a
  degree needs a decimal input.

### A screen diagonal in inches and a distance

The caller gives the diagonal, as screens are sold, and the distance. The screen's shape is taken
from the frame.

* Good, because the diagonal is the number people know.
* Bad, because a 4:3 video on a 16:9 screen would be given the wrong picture size.
* Bad, because the diagonal and the shape need a square root before any window can be sized.

### The solid angle of the field on the screen

WCAG states the limit as 0.006 steradians. The region of the screen that fills a solid angle is
found per position, and the flash area is weighed by the angle each pixel covers.

* Good, because it is the quantity the criterion names.
* Bad, because a pixel's solid angle depends on where the viewer looks, which a file does not say.
* Bad, because ADR 0049 already decided a window of one size at every position.

## More Information

The values in 60-digit decimal arithmetic: `tan(5 degrees)` is 0.0874886635259240052...,
`2 * tan(5 degrees)` is 0.174977327051848..., and `sqrt(pi) * tan(5 degrees)` is
0.155069618577100.... The stored side constant is rounded down, so a window is never larger than
the exact value gives.

A 23 inch screen at 16:9 measures 509.2 by 286.4 mm. Stated as 509 by 286 mm, its height decides
the scale, 3.776 pixels per millimetre for a 1920 by 1080 frame, and the side is 416.3 pixels.
With the unrounded size the side would be 415.7. The proposal rounds the angle of a pixel, 0.02137
degrees, to 0.0213 and gets 416.1. The three agree to within a pixel.

The default viewing condition stays as ADR 0021 and ADR 0049 decided it: a display of 1920 by
1080 CSS pixels and each rule set's own rectangle.
