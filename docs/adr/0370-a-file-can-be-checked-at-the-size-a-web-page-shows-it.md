---
status: accepted
date: 2026-12-08
decision-makers: ["martinfrancois, for the option's name `--shown-at` with the unit `px` in the value, on [issue 404, check a file at the size a web page shows it](https://github.com/martinfrancois/seizurecheck/issues/404)", "implementing coding agent, for the rest"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A file can be checked at the size a web page shows it

Narrowed by [ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md):
a size shown at takes the fine end of the pattern band from 3,240 CSS pixels, 3 heights of the
1920 x 1080 display, not 3,456.

Narrowed by [ADR 0444](0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md): a window
is the field rounded up, not down, so it holds the pixel the page's block reaches into, and the
area limit is a share of the field's own area.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md):
the mix of options that this record refuses ends the run with code 3.

## Context and Problem Statement

A web auditor checks content at the size a page shows it: a GIF in an `img` element at 300 by
200 CSS pixels, or a banner video at 640 by 360 with no full-screen control. WCAG's Understanding
page for Success Criterion 2.3.1 says to analyse content at the largest scale a user may view it.
For a video with a full-screen control that is the whole screen, which the default of
[ADR 0021](0021-viewing-condition-default-with-override.md) takes to be 1920 by 1080 CSS pixels.
For an element shown at a fixed size it is that size.

Before this record, seizurecheck could not be told that a file is shown at N by M CSS pixels.
The default treats every file as filling a 1920 by 1080 display, so a 300 by 200 GIF is measured
as if blown up 5.4 times, to 1620 by 1080: a GIF whose 150 by 120 patch flashes fails WCAG with
a window of 63 by 47 pixels, though at its real size all of it lies in one of WCAG's 341 by 256
blocks and its 18,000 flashing pixels are under the 21,824 that a quarter of the block allows.
The only other way, a stated screen and distance, needs millimetres worked out at 96 CSS pixels
per inch and uses the geometric field of
[ADR 0367](0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md),
about twice WCAG's block, which also passes a 200 by 150 patch.

A full-screen video can be larger than the default too. On a display with a CSS viewport of 2560
by 1440, such as a 1440p monitor at 100% scaling, WCAG's block covers 255 by 192 pixels of a 1920
by 1080 frame, a limit of 12,240 flashing pixels instead of 21,824
([issue 404](https://github.com/martinfrancois/seizurecheck/issues/404)).

How does a user state the size a page shows a file at, and what do the rule sets measure then?

## Decision Drivers

* A web auditor states what the page says: a size in CSS pixels, as in its markup or its styles.
* WCAG's own estimate of the 10 degree field, 341 by 256 CSS pixels, is the measure for web
  content, as the default already applies it.
* A missed hazard is worse than a false rejection: where the input leaves a choice, the stricter
  reading applies.
* Values with a unit take one form and one parser
  ([ADR 0369](0369-a-screen-and-a-distance-are-stated-with-their-units.md)).
* Until version 1.0.0 options and report fields change without an alias
  ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)).

## Considered Options

* `--shown-at WxHpx`: each rule set's own CSS-pixel window, scaled to the frame from the size shown at
* A stated screen in millimetres at 96 CSS pixels per inch, seen from 711 mm
* `--shown-at-css-px WxH`, the unit in the option's name

## Decision Outcome

Chosen option: "`--shown-at WxHpx`: each rule set's own CSS-pixel window, scaled to the frame
from the size shown at", because it measures web content with WCAG's own block at the size the
page shows it, gives the expected results of issue 404, and fits the family of values with a
unit.

How it works:

- The size is the one at which the page draws the file's picture, in CSS pixels of 100% browser
  zoom. For an `img` or a `video` whose picture fills its element that is the element's size; for
  a picture letterboxed inside its element (`object-fit: contain`) or cropped by it (`cover`) it
  is the picture's own drawn size, not the element's. A full-screen video is a picture
  letterboxed in the screen: a 16:9 video on a 2560 by 1600 CSS viewport is drawn at 2560 by
  1440.
- `--shown-at SIZE` takes a width and a height in whole CSS pixels, joined by `x`, with the unit
  `px` written right after the last number: `300x200px`. The parser of ADR 0369 reads it and
  refuses a value in the same words, with the unit required. A fraction of a CSS pixel is
  refused with each side rounded up as the example, such as "300.5x200.25px is not whole CSS
  pixels; round each side up, such as 301x201px": a larger size makes the windows smaller,
  the strict side for a flash in one place. Each side is from 1 to 4,294,967,295.
- `--shown-at` takes no `--screen` and no `--distance`. A size on a page and a screen seen from a
  distance are two models with two windows; mixing them has no meaning, so the command refuses
  the mix with exit code 2: "--shown-at is the size a web page shows the file at, and --screen
  and --distance describe a screen seen from a distance: give one or the other".
- The core's `ViewingCondition::ShownAt` holds the size. WCAG measures its 341 by 256 block and
  the Trace proposal its 416 by 416 square, each in CSS pixels scaled to the frame and rounded
  down, as the default does after [ADR 0049](0049-flash-area-windows-scale-with-the-frame.md).
  The window can be larger than the frame, and the limit stays a quarter of the whole window:
  that is how a 300 by 200 GIF shown at 300 by 200 passes with 18,000 flashing pixels and fails
  with 30,000. WCAG's 0.1 degree for fine patterns, 3.41 CSS pixels, is scaled the same way.
- Each direction is scaled on its own: a window's width is the CSS width times the frame's width
  over the shown width, and its height the CSS height times the frame's height over the shown
  height, each rounded down to whole pixels of the file and at least 1, as
  [ADR 0049](0049-flash-area-windows-scale-with-the-frame.md) rounds the default's, and at most
  4,294,967,295. A size of another shape than the frame is a picture the page stretches, as an
  `img` does by default (`object-fit: fill`), and WCAG's block on that page covers these pixels
  but for that rounding. On a picture drawn larger than the file the block can reach into part
  of one more pixel of the file, which the window leaves out; the default does the same with a
  file smaller than its display
  ([issue 621](https://github.com/martinfrancois/seizurecheck/issues/621)). A scale of the smaller of the two directions in both would make the window shorter or
  narrower than the page's block; two flashing bands that the block holds together then fit it
  only one at a time and pass. For a size of the file's own shape both scales are equal.
- An angle has one size in pixels, so the fine-pattern size and the pattern band take the scale
  of the direction that holds fewer pixels for the fine end, where fewer pixels count as fine,
  and the direction that holds more for the coarse end, where more count as coarse. A stripe
  that counts in either direction of a stretched picture counts. The figures in cycles per
  degree of a pattern on a stretched picture are bounds, not the figure of its orientation.
- The pattern band keeps the default's distances, 3.2 to 9 heights of a 1080-pixel-high display,
  3,456 to 9,720 CSS pixels: the page is on a screen and the viewer is as far from it as by
  default. For a size of the file's own shape this is the band of a frame of that many pixels on
  the default display.
- The broadcast rule sets measure flashes on the whole frame, so their flash verdicts are the
  same as by default. Their pattern verdicts change with the band.
- Two interpretations name what the verdicts rest on, relied on only with a size shown at:
  `window-scales-with-the-size-shown-at` for WCAG and the Trace proposal and
  `pattern-distance-at-a-size-shown-at` for the rule sets with a pattern rule.
- The JSON report's `viewing_condition` has `source` `shown_at`, with `shown_width_css_px`,
  `shown_height_css_px`, `pattern_nearest_viewing_distance_css_px` and
  `pattern_farthest_viewing_distance_css_px`. The schema stays at version 1.0, as every change
  before the first release does
  ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)).
- The summary's line labelled "Screen" reads "shown at 300×200 CSS pixels, as you stated", with
  ", patterns seen from 3,456–9,720 CSS pixels away" when a pattern rule relies on it, and no
  hint to state a screen. The HTML report names the size and the pattern distances, as it names
  the default's display and distances, whichever rule sets were checked.
- `--help`, the README and [Reading the output](../reading-the-output.md) say which size to state
  for an image, for a video with and without a full-screen control, and at which browser zoom.

### Consequences

* Good, because an auditor copies the size from the page, `--shown-at 300x200px`, with nothing to
  convert.
* Good, because a larger full-screen viewport than the default can be checked, such as
  `--shown-at 2560x1440px`, where the WCAG limit is 12,240 pixels of a 1920 by 1080 frame
  instead of 21,824.
* Good, because a stretched picture is measured with the window the page shows, in each
  direction.
* Bad, because a letterboxed or cropped picture stated by its element's size is measured with a
  window of the wrong shape, which can pass a hazard as well as fail one: a 1920 by 1080 video
  full screen on a 2560 by 1600 viewport, stated as 2560x1600px, gets 255 by 172 pixels for WCAG
  where its picture, 2560 by 1440, gives 255 by 192. `--help` and the documentation say to state
  the picture's drawn size.
* Bad, because the size depends on the page and on the browser zoom, which the file does not
  record, so the auditor has to find it.
* Neutral, because the default stays 1920 by 1080; whether it moves to a larger viewport is a
  separate question for martinfrancois (issue 404 left it open, ADR 0021 ties the default to
  Trace's test videos).

### Confirmation

- `a_file_shown_at_a_size_on_a_page_is_measured_in_that_many_css_pixels`,
  `a_size_shown_at_replaces_the_default_in_the_summary_and_the_report`,
  `a_size_shown_at_that_is_not_whole_css_pixels_is_refused` and
  `a_size_shown_at_takes_no_screen_or_distance` in `crates/seizurecheck-cli/tests/cli.rs` run the
  command on a 300 by 200 animation with a flashing patch of 150 by 120 and of 200 by 150, check
  the summary, the JSON fields, every refusal and the mix with `--screen` or `--distance`.
- `crates/seizurecheck-core/tests/flash/shown_at.rs` holds the windows (255 by 192 at 2560 by
  1440 on 1920 by 1080, 341 by 256 at 300 by 200 on 300 by 200, each direction on its own for
  another shape, the smallest and the largest size), the limits at their edges, two flashing
  bands on a stretched picture that fail, the fine-pattern size and the interpretations.
- The band table test of `crates/seizurecheck-core/src/pattern/band.rs` holds the band at sizes
  shown at, a stretched one among them.

## Pros and Cons of the Options

### `--shown-at WxHpx`: each rule set's own CSS-pixel window, scaled to the frame from the size shown at

The default's model with the size shown at in place of the 1920 by 1080 display.

* Good, because WCAG's block is measured where WCAG defines it, in CSS pixels at the size the
  user sees.
* Good, because one parser reads it with the other values that carry a unit.
* Bad, because a third way to state a viewing condition, next to the default and a stated screen.

### A stated screen in millimetres at 96 CSS pixels per inch, seen from 711 mm

No new option: the documentation tells the auditor to convert the size to millimetres and state
a distance at which a CSS pixel spans WCAG's 0.0213 degrees.

* Good, because nothing changes in the code.
* Bad, because a stated screen gets the geometric field of ADR 0367, about twice WCAG's block,
  which passes the 200 by 150 patch that WCAG's block fails.
* Bad, because the auditor converts two numbers and picks a distance by a rule nobody would guess.

### `--shown-at-css-px WxH`, the unit in the option's name

The name issue 404 first put forward, with bare numbers.

* Good, because the value is two plain numbers.
* Bad, because it would be the one option left with its unit in its name after ADR 0369; in CSS
  `px` is the CSS pixel, so `--shown-at 300x200px` says the same in the family's form, as
  martinfrancois noted on issue 404 on 2026-12-07.

## More Information

- Window sizes, in exact integer arithmetic: 341 times 1920 / 2560 is 255.75, rounded down to
  255, and 256 times 1080 / 1440 is 192; a quarter of 255 by 192 is 12,240. 416 times 0.75 is
  312, a quarter of 312 by 312 is 24,336. At 300 by 200 on a 300 by 200 frame the scale is 1 and
  the windows are 341 by 256 and 416 by 416; a quarter of the first is 21,824.
- Stated as 2560x1600px, a 1920 by 1080 frame has scales of 0.75 across and 0.675 down: 341
  times 0.75 = 255.75 and 256 times 0.675 = 172.8, so 255 by 172.
- Browser zoom makes a CSS pixel larger on the screen. A picture drawn at 300 by 200 CSS pixels
  at a zoom of 200% covers what 600 by 400 CSS pixels cover at 100%, so `--shown-at 600x400px`
  checks it at that zoom: the drawn size at that zoom, after the page reflows, times the zoom,
  also where the page then clips it or scrolls. A larger zoom gives a smaller window, stricter
  for a flash in one place; a smaller zoom gives a window that reaches flashes further apart, so
  each zoom is a check of its own. A full-screen video fills the screen at any zoom.
