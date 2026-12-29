---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent, under martinfrancois's instruction of 2026-12-20 to implement the 0.4.0 milestone issues]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A stated field is also a rectangle as tall as the 10 degree circle

Narrowed by [ADR 0574](0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md): the
memory estimates count the extra windows.

## Context and Problem Statement

On a stated screen WCAG measures the 10 by 7.5 degree rectangle of technique G176
([ADR 0367](0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md)),
and the Trace Center 2024 proposal the square with the area of a 10 degree circle
([ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md)). Both
rule sets put their limit as a quarter of a 10 degree field of view, and that field is round. A
narrow column through the middle of the circle holds a quarter of it sooner than a column of
either rectangle does.

On a 1920 by 1080 frame on 509 by 286 mm seen from 711 mm, a white column over the whole height
failed WCAG from 118 columns and Trace from 104, where the circle, about 470 pixels across, holds a
quarter of its area in 93. Columns of 93 to 117 pixels passed a stated WCAG run, and 93 to 103 a
stated Trace run ([issue 612](https://github.com/martinfrancois/seizurecheck/issues/612)). The
issue asked for the cost of a second window search to be measured before choosing.

## Decision Drivers

* A missed hazard is worse than a false rejection: where the reading leaves a choice, the stricter
  side wins.
* The default viewing condition keeps the windows the rule sets name in CSS pixels, so the
  recorded real-footage verdicts and the speed of a default run do not change.
* Every part of the analysis measures rectangles with integral images, in about a millisecond a
  frame for 1920 by 1080.

## Considered Options

* Also measure a rectangle as tall as the circle and of its area
* Measure the circle itself
* Also measure the rule set's own rectangle turned upright
* Keep one window and record the gap

## Decision Outcome

Chosen option: "Also measure a rectangle as tall as the circle and of its area", because on the
two 1920 by 1080 screens measured at 711 mm a column first fails at 93 pixels, as it
does for the circle. Searching the circle took hundreds of times as long as searching the
rectangle on the test masks. At 7680 by 4320 on the 509 by 286 mm screen, the rectangle
first fails at 369 columns, a few columns before the circle.

The rectangle is 10 degrees high, `2 * tan(5 degrees)` = 0.17498 times the viewing distance, and
as wide as gives it the circle's area, `pi / 2 * tan(5 degrees)` = 0.13743 times the distance.
Both factors are rounded down to 10^-12. The window rounds each side up to a whole pixel.
The limit uses the area before the sides round up
([ADR 0444](0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md)).
A column through it holds the same share as a column through the middle of the
circle, and a little more than the circle once the column is wide, because the circle narrows
towards its edges and the rectangle does not.

On a stated screen WCAG measures it standing up, besides the G176 rectangle. A band of rows fills
a quarter of the G176 rectangle, 7.5 degrees high, before it fills a quarter of the circle, so
WCAG needs no rectangle of the circle lying down. The Trace proposal measures it standing up and
lying down, besides its square, which is shorter than 10 degrees both ways. A frame fails when it
fails in any of these windows. The default viewing condition and a size shown at keep one window
each: there the windows are the rule sets' own numbers in CSS pixels.

Each extra window is another state of the rule set, measured as the first one is and joined to
it as a second reading of luminance transitions joins
([ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)).
The Trace proposal admits a transition through its synchrony gate in a window
([ADR 0046](0046-trace-2024-admits-transitions-through-a-synchrony-gate.md)), so each of its
windows admits transitions on its own. A failure reports the window it was measured in, and
across windows of different sizes the larger share of the field wins. The report gives the
area and the limit as shares of the whole window. The result names the interpretation `ten-degree-field-also-as-tall-as-the-circle` and lists the other
windows next to the rule set's own.

### Consequences

* Good, because on 509 by 286 mm from 711 mm the standing window is 369 by 470 pixels.
  A full-height column 92 pixels wide fills 43,240 pixels. At 93 it fills 43,710.
  Both rules first fail at 43,336 pixels. The Trace proposal also fails a full-width band
  from 93 rows. On 508 by 286 mm the window is 370 by 471 and the threshold is 43,412
  pixels. Both column tests and the Trace band test still first fail at 93.
* Good, because the default viewing condition analyses as before, and with it every recorded
  real-footage verdict.
* Bad, because a stated run measures WCAG in two windows and the Trace proposal in three, so the
  window searches of those rule sets run two and three times. The fused batch path, which plans for
  one window a rule set, declines a stated run with extra windows. Measured with the release
  program and `--standard wcag-2-3-1,trace-2024`, now `--rule-set wcag-2-2-sc-2-3-1,trace-2024`, on
  two 1920 by 1080 clips at 30 frames per second, a stated run (`--screen 509x286mm --distance 711mm`) took 19% longer than a default run
  of the same revision on the 1423 frames of `Arm-Stroboscope_RaumZeitPiraten.mp4` (10.2 s against
  8.6 s), where before this change it took 3.5% longer (7.8 s against 7.5 s). Its peak memory
  grew from 0.98 GB to 1.28 GB, and on the 242 frames of `big-buck-bunny-fast-cuts-1080p30.mp4`
  from 0.86 GB to 1.05 GB. A default run is unchanged. The memory estimate of the command does not
  depend on the viewing condition and does not count the extra windows.
* Neutral, because the flash area of a failure found in another window is a share of that window,
  which the report gives with its size. The JSON report lists the other windows in
  `other_windows`, a list that is empty where there are none. The HTML report names every window.

### Confirmation

`crates/seizurecheck-core/tests/flash/stated_viewing.rs` checks both screens at 711 mm.
WCAG and the Trace proposal pass 92 columns and fail 93. A full-width band fails Trace
from 93 rows on either screen and from 104 by default. The result lists the standing
window for WCAG and both orientations for Trace.
`crates/seizurecheck-core/tests/rule_set.rs` pins the factors.

## Pros and Cons of the Options

### Also measure a rectangle as tall as the circle and of its area

A second window, 10 degrees high with the area of the 10 degree circle, measured beside the rule
set's own window, standing up for both rule sets and also lying down for the Trace proposal.

* Good, because on the 1920 by 1080 screens measured at 711 mm a column or a band through the
  middle of the field fails where the circle fails it, one pixel early at most. With a larger
  field in pixels, from further away or on more pixels, it can fail a few pixels early: at 1420 mm
  on the same screen the Trace proposal fails 185 columns, where the circle needs 186. It never
  fails later than the circle.
* Good, because it reuses the window search, the joined states and the reports as they are.
* Bad, because each extra window is a full window search, in a stated run only.
* Bad, because a shape the circle holds and no rectangle does, such as a thin ring around its
  edge, is still measured by rectangles alone.

### Measure the circle itself

The exact share of a round window, the pixels whose centres lie inside the circle.

* Good, because it is the field the rule sets describe.
* Bad, because it is costly. A standalone program measured it on 1920 by 1080 masks against a
  circle 470 pixels across, with one prefix sum per row. Searching every position of the circle
  took about 500 ms a frame. Skipping positions whose bounding square already holds too little
  brought an empty frame to 0.6 ms and a full-height column to about 124 ms. A frame where every
  fifth pixel flashes still took 470 to 490 ms, because every bounding square there holds a
  quarter or more. The rectangle search took about 0.5 ms on the same masks.
* Bad, because every part of the analysis that holds a rectangle, the area limit, the red cohorts,
  the synchrony gate, the bounds and the display focus, would need a round counterpart.

### Also measure the rule set's own rectangle turned upright

A second window that is the rule set's own window with its sides swapped, so the G176 rectangle
stands 10 degrees high.

* Good, because it is the window the rule set already names.
* Bad, because the G176 rectangle standing up, 352 by 469 pixels, fails a column from 88: stricter
  than the circle by five columns, where the rectangle of the circle is one column early at most.
  The Trace square turned is the same square.

### Keep one window and record the gap

Each rule set keeps the one window it measures today, and the documented limit stays.

* Good, because it costs nothing.
* Bad, because columns of 93 to 117 pixels keep passing a stated WCAG run, and the gap is a missed
  hazard.
