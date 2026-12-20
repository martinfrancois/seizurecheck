---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Flash area windows scale with the frame, round down, and are evaluated at every position

Narrowed by [ADR 0367](0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md):
on a stated screen WCAG measures the 10 by 7.5 degree rectangle of technique G176, and the square
with the area of a 10 degree circle holds for the Trace proposal only.

Narrowed by [ADR 0444](0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md): a window
is the field rounded up, not down, and the area limit is a share of the field's own area, so a
compact area no longer fails early.

## Context and Problem Statement

WCAG limits the flash area to 25% of any 10 degree field and estimates the field as 341 x 256
pixels. martinfrancois decided that seizurecheck applies this rectangle to a 1920 x 1080 frame and
scales it to the file's resolution, and that a user can state a real screen size and viewing
distance instead ([ADR 0021](0021-viewing-condition-default-with-override.md)). The Trace 2024
proposal names three area limits: 25% of a 10 degree field for a known screen and distance, 25% of
the screen for a television of unknown size, and 25% of any 416 x 416 CSS pixels for a screen of
unknown type and size. The 416 x 416 window belongs to the Trace 2024 rule set only
([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)). Open are: which of the proposal's
three limits applies to a file, how to scale for other aspect ratios, how to round, what shape a
field has when the user states a viewing condition, and how to test "any" window without missing
one.

## Decision Drivers

* "Any" window must mean every position, exactly.
* The same file must get the same verdict at any decode size.
* Trace's WCAG area sets apply 341 x 256 to 1920 x 1080.
* Where rounding is needed, the stricter reading applies.

## Considered Options

* A grid of fixed windows
* Every position on an integral image, window scaled by the larger axis ratio and rounded down
* Every position on an integral image, window scaled and rounded to nearest

## Decision Outcome

Chosen option: "Every position on an integral image, window scaled by the larger axis ratio and
rounded down", because it is exact, costs one pass over the frame, and never makes the window
larger than the field it stands for.

With `k = max(width / 1920, height / 1080)`, the WCAG window is `floor(341 * k)` by
`floor(256 * k)` and the Trace window `floor(416 * k)` square, at least 1 pixel each. A stated
viewing condition replaces either by a square with the pixel area of a 10 degree circle. WCAG
fails above 25% of the window, the Trace proposal at 25% or more.

Under the Trace 2024 rule set a file gets the 416 x 416 window, the proposal's limit for a screen
of unknown type and size, because a file does not say where it will be shown and Trace's own lists
expect that window (step 1b). A stated viewing condition selects the proposal's limit for a known
screen. The limit of 25% of the screen for a television is not applied: at 1920 x 1080 it allows
518,400 pixels where the window allows 43,264, and the proposal's own note says it was kept for
backward compatibility.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md):
martinfrancois's decision for the WCAG window (ADR 0021); step 1b for the Trace window; step 1a for
the equal-area square, which is the Trace proposal's own derivation; the stricter reading for
rounding down.

### Consequences

* Good, because 1920 x 1080 gives 341 x 256 and 3840 x 2160 gives 682 x 512, martinfrancois's
  numbers.
* Good, because a letterboxed or portrait file is scaled as it would be shown on the reference
  display.
* Bad, because rounding down makes a compact area fail slightly early at resolutions that are
  not a multiple of 1920 x 1080: by 0.5% of a window at 1280 x 720 and by 1% at 640 x 360.
* Bad, because the integral image is one more pass per frame and kind, skipped when the whole
  flash area is too small to fill a quarter of a window.

### Confirmation

The three WCAG area sets must agree with their lists except the four videos on masks `f011` and
`f012`, which are below 25%. Tests must hold a mask of exactly 21,824 pixels in one window, one
more and one less, and the same at 1280 x 720 and 3840 x 2160.

## Pros and Cons of the Options

### A grid of fixed windows

The frame is cut into tiles of the window size, with or without overlap.

* Good, because it is cheap.
* Bad, because an area that straddles tile borders is split and can pass when a window placed over
  it would fail.

### Every position on an integral image, window scaled by the larger axis ratio and rounded down

A summed-area table gives the count of any rectangle in four reads, so every position is tested.

* Good, because it is exact and its cost does not depend on the window size.
* Good, because the rounded-down window holds fewer pixels than the true field, so 25% of it is
  reached no later than 25% of the true field for an area that fits inside.

### Every position on an integral image, window scaled and rounded to nearest

The same, with the window size rounded to the nearest pixel.

* Good, because the error is spread to both sides.
* Bad, because for half of all resolutions the window is larger than the field, which lets an
  area that covers 25% of the true field pass.

## More Information

The equal-area square for a stated viewing condition follows the Trace proposal, whose 416 pixels
are the side of a square with the area of a 10 degree circle at 0.0213 degrees per CSS pixel (a
circle 469.5 pixels across holds about 173,100 pixels; 416 x 416 is 173,056). WCAG's page gives its
rectangle for a 1024 x 768 display; applying it to 1920 x 1080 is martinfrancois's decision on the
viewing condition and what Trace's sets assume.
