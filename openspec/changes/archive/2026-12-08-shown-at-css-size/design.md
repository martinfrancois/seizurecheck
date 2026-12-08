## Context

The core had two viewing conditions: the default, whose windows are each rule set's estimate in
CSS pixels scaled from a 1920 by 1080 display, and a stated screen and distance, whose windows
are geometric fields (ADR 0367). Issue 404 asks for the first model at another CSS size.

## Goals / Non-Goals

**Goals:** WCAG's block and Trace's square at the size a page shows a file; the expected results
of issue 404; refusals in the words of ADR 0369; no change without the option.

**Non-Goals:** moving the default to a larger viewport, which issue 404 leaves to martinfrancois;
reading the size from a web page.

## Decisions

- `ViewingCondition::ShownAt(ShownAt)` with `ViewingCondition::shown_at(width, height)`, which
  refuses a side of 0. `ViewingCondition::window` and `pixels_of_angle` treat it as the default
  with another CSS size, each direction of a window scaled on its own, as a page stretches a
  picture; `frame_pixels_per_screen_unit` takes `Ratio::smaller` for an angle.
- The pattern band keeps the default's distances and takes the smaller scale for its fine end and
  the larger for its coarse end; for a size of the file's own shape both are equal.
- `ReliedOn::ShownAt` names the two new interpretations; `ReliedOn::DefaultViewingCondition` now
  holds for the default alone.
- `quantity::shown_at` reads two numbers with the unit `px` through the same `Form`. A `Form` now
  checks a suggested value by reading it whole with the option's own parser, so a suggestion is
  never refused in turn; a fraction of a CSS pixel is refused with each side rounded up.
- The report's `ViewingCondition::ShownAt` holds the size and the pattern distances in CSS pixels,
  3,456 and 9,720. A report validates two stripe distances for it, as for the default.

## Risks / Trade-offs

- A letterboxed or cropped picture stated by its element's size gets a window of another shape
  than the page's, which can pass a hazard; the docs say to state the picture's drawn size.
- The size depends on the page and the zoom; the docs give the rule for each case.
