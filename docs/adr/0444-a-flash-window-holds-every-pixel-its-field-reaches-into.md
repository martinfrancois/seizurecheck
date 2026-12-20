---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 621, a flash window of whole file pixels can leave out part of the block on a picture drawn larger than the file](https://github.com/martinfrancois/seizurecheck/issues/621), which martinfrancois put in milestone 0.4.0 as a missed hazard"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A flash window holds every pixel its field reaches into

## Context and Problem Statement

WCAG 2.3.1 and the Trace Center 2024 proposal limit the flash area to a quarter of a 10 degree
field. seizurecheck measures the field as a window of whole pixels of the frame and tests it at
every position. The field rarely covers whole pixels: under the default a 1280 by 720 file gets a
WCAG field of 227.33 by 170.67 pixels. ADR 0049 rounded each side down, so the window never held
more than the field, and the area limit was a quarter of the window's pixels.

Issue 621 shows the cost. A 100 by 256 file fills the height of the default display, so the WCAG
field is 80.83 by 60.68 pixels and the window was 80 by 60. When full-height columns 0 to 19 and
80 to 99 flash, no window of 80 columns holds more than 20 of them, exactly a quarter, and WCAG
passed. The field at column 0 also covers 0.83 of column 80, 25.8% of it flashes, and the text
fails it. The same happens with `--shown-at` on a picture drawn larger than the file, and with a
stated screen.

How does the window cover the field without giving a compact patch a limit larger than the
field's?

## Decision Drivers

* No placement of the field that breaks the limit may pass.
* The limit must be the rule's share of the field, not of a larger window.
* The verdict stays deterministic integer arithmetic
  ([docs/agents/rust-style.md](../agents/rust-style.md)).
* The analysis keeps its integral images and the fast paths that sum whole pixels in a window.

## Considered Options

* Round the window up and keep the limit a share of the field's own area
* Weigh the pixels at the window's edges by the part of them the field covers
* Round the window up and take the limit as a share of the window's pixels
* Keep the window rounded down and name the gap

## Decision Outcome

Chosen option: "Round the window up and keep the limit a share of the field's own area", because
it misses no placement of the field, keeps the field's limit, and changes no counting kernel.

The field's width and height are kept as exact fractions of whole numbers, and so is its area.
The window is each side rounded up, at least one pixel. The area limit
compares the flashing pixels of a window with the rule's share of the field's area, in whole
pixels. Where the share reduces to one over a whole number, as a quarter does, the field's area
is rounded down for a limit broken by more than it (WCAG) and up for one broken by the limit
itself (Trace). Either way a count of whole pixels breaks the rounded limit exactly when it breaks
the limit on the field's exact area. Any other share gets the area rounded down. A field under
one pixel counts as one. A window larger than the frame keeps its field for the limit, as ADR 0049
says.

The same holds for the default, a stated screen and a size shown at, and for every use of a
window: the luminance and red flash areas, Trace's admission of each transition, the synchrony
gate and the display focus.

Why no field is missed: as the field slides, the flashing area under it changes linearly between
the places where one of its edges crosses an edge of a pixel. So it is largest at such a place,
where in each direction one edge of the field lies on an edge of a pixel. A window rounded up
holds the whole field there, and it counts each pixel the field covers in part as a whole one.
So when some placement of the field holds more than the limit, some window does too.

Trace's admission asks for a field that holds the pixel whose transition it admits, and reads that
as holding the whole pixel, as the window of ADR 0046 does. Holding the pixel bounds where the
field can lie by edges of that pixel, so the largest placement still has one edge of the field on
an edge of a pixel in each direction, and the window that holds that field holds the pixel too. A
field that covers only a part of the pixel does not hold it.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md):
step 1a, the rule's own wording, for the limit as a share of the 10 degree field; the stricter
reading for counting a pixel the field reaches into as a whole one.

### Consequences

* Good, because the issue's columns fail WCAG: the window at column 0 holds 21 columns of 61
  rows, 1,281 pixels, and more than a quarter of the field's 4,904 pixels starts at 1,227.
* Good, because a compact patch gets the field's own limit. The early failure that ADR 0049
  named ends: at 1280 by 720 WCAG fails from 9,700 pixels where it failed from 9,648, which was
  stricter than the field.
* Good, because the integral images and every fast path keep summing whole pixels of a window.
  Only the region the limit is a share of changes.
* Neutral, because at 1920 by 1080 and 3840 by 2160 the default fields cover whole pixels, so no
  window and no verdict changes there, and the results on the Trace Center's test media stay the
  same.
* Bad, because a flash spread to the window's edges can fail a little early: the window counts
  the whole of a row and a column that the field covers in part. On a 1920 by 1080 frame on a
  screen of 509 by 286 mm seen from 711 mm, a full-height column of 117 pixels fails WCAG, while
  the field's 351.45 rows of it hold 41,120 pixels, below the limit of 41,165.2.
* Bad, because a report gives the limit of an area in a window as a share of the window's
  pixels, so a window larger than its field reads a limit such as 24.878168% in place of 25%.
  The report gives the field's pixels beside the window's size.
* Bad, because the analysis versions of WCAG and Trace rise, and a verdict under them can change
  wherever the field does not cover whole pixels, as on a stated screen.

### Confirmation

Tests hold the issue's columns, the window sizes and the first failing pixel count at 1280 by
720, 640 by 480, 1080 by 1920, 480 by 270, a 4 by 4 frame, the stated screens and the sizes shown
at, each worked out in exact fractions outside the code. A report test checks that a window of
12 by 9 pixels for a field of 96.996 reads a limit of 24 of its 108 pixels.

## Pros and Cons of the Options

### Round the window up and keep the limit a share of the field's own area

Round each side of the window up to a whole pixel. Use the exact area of the 10 degree field
to set the limit on how many pixels may flash.

* Good, because it passes no hazard that the field holds.
* Good, because the limit is the rule's.
* Bad, because a spread flash can fail by up to one partial row and one partial column.

### Weigh the pixels at the window's edges by the part of them the field covers

Count only the part of each flashing pixel that lies inside the field, as the issue proposes.

* Good, because it measures the field exactly at the positions it tests.
* Bad, because every kernel that sums a window, among them the integral image, the batched
  luminance and red passes, Trace's admission and the red cohorts, would need weighted sums of
  the edge rows and columns at every position, in fixed point, with new code in each fast path.
* Bad, because the field also lies between pixel edges, so exact weights at whole-pixel positions
  alone would still miss the largest placement unless the positions moved in fractions of a
  pixel too.

### Round the window up and take the limit as a share of the window's pixels

Round each side up to a whole pixel and use the area of that larger window to set the limit.

* Good, because it is the smallest change.
* Bad, because a compact patch gets a limit larger than the field's: at 1280 by 720 WCAG would
  allow 9,747 pixels where the field allows 9,699. The issue rules it out for this reason.

### Keep the window rounded down and name the gap

Round each side down to a whole pixel. Document which flashes the smaller window can miss.

* Good, because nothing changes.
* Bad, because it passes flashes that break the rule, as the issue's columns show.

## More Information

[ADR 0049](0049-flash-area-windows-scale-with-the-frame.md) chose the window rounded down "never
larger than the field", and [ADR 0370](0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md)
applied it at a size shown at. This record replaces that rounding and keeps the rest of both.
[ADR 0367](0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md)
sets the field on a stated screen. The analysis versions follow
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md).
