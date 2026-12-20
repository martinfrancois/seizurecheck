---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent, under martinfrancois's instruction of 2026-12-20 to implement the 0.4.0 milestone issues]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A stated field is also a rectangle as tall as the 10 degree circle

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
1920 by 1080 screens measured at 711 mm it fails the columns the circle fails, one column early at
most, at the cost of one more window search on a stated screen, where the circle costs hundreds of
times more. On more pixels it can fail a few columns earlier than the circle: at 7680 by 4320 on the same
screen it fails 369 columns, where the circle reaches a quarter at about 371.

The rectangle is 10 degrees high, `2 * tan(5 degrees)` = 0.17498 times the viewing distance, and
as wide as gives it the circle's area, `pi / 2 * tan(5 degrees)` = 0.13743 times the distance.
Both factors are rounded down to 10^-12 and the window to whole pixels, as the other stated
windows are. A column through it holds the same share as a column through the middle of the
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
across windows of different sizes the larger flash area is the larger share of its window. The
result names the interpretation `ten-degree-field-also-as-tall-as-the-circle` and lists the other
windows next to the rule set's own.

### Consequences

* Good, because on 509 by 286 mm from 711 mm, where the rectangle is 368 by 469 pixels, a
  full-height column fails WCAG from 93 columns, as the circle does, and the Trace proposal from
  92. A full-width band fails Trace from 92 rows instead of 104. On the display of 96 pixels per
  inch, 508 by 286 mm, the rectangle is 369 by 470, and both rule sets fail a column and Trace a
  band from 93.
* Good, because the default viewing condition analyses as before, and with it every recorded
  real-footage verdict.
* Bad, because on 509 mm the Trace proposal fails a column of 92. It counts a quarter or more, and
  92 of 368 columns are a quarter exactly, where the circle holds 24.8% in that column. The rectangle never
  holds less of a column than the circle, so the error is on the strict side.
* Bad, because a stated run measures WCAG in two windows and the Trace proposal in three, so the
  window searches of those rule sets run two and three times. The fused batch path, which plans for
  one window a rule set, declines a stated run with extra windows. Measured with the release
  program and `--standard wcag-2-3-1,trace-2024` on two 1920 by 1080 clips at 30 frames per
  second, a stated run (`--screen 509x286mm --distance 711mm`) took 19% longer than a default run
  of the same revision on the 1423 frames of `Arm-Stroboscope_RaumZeitPiraten.mp4` (10.2 s against
  8.6 s), where before this change it took 3.5% longer (7.8 s against 7.5 s). Its peak memory
  grew from 0.98 GB to 1.28 GB, and on the 242 frames of `big-buck-bunny-fast-cuts-1080p30.mp4`
  from 0.86 GB to 1.05 GB. A default run is unchanged. The memory estimate of the command does not
  depend on the viewing condition and does not count the extra windows.
* Neutral, because the flash area of a failure found in another window is a share of that window,
  which the report gives with its size. The JSON report lists the other windows in
  `other_windows`, a new optional field that takes `schema_version` from 1.0 to 1.1, and the HTML
  report names every window.

### Confirmation

`crates/seizurecheck-core/tests/flash/stated_viewing.rs` pins the boundaries: WCAG passes a
full-height column of 92 and fails 93 on both screens of 711 mm, the Trace proposal passes 91 and
fails 92, a full-width band fails Trace from 92 rows on a stated screen and from 104 by default,
and the result lists the windows 368 by 469 for WCAG and 368 by 469 and 469 by 368 for Trace.
`crates/seizurecheck-core/tests/rule_set.rs` pins the factors.

## Pros and Cons of the Options

### Also measure a rectangle as tall as the circle and of its area

A second window, 10 degrees high with the area of the 10 degree circle, measured beside the rule
set's own window, standing up for both rule sets and also lying down for the Trace proposal.

* Good, because on the 1920 by 1080 screens measured at 711 mm a column or a band through the
  middle of the field fails where the circle fails it, one pixel early at most. With a larger
  field in pixels, from further away or on more pixels, it can fail a few pixels early: at 1420 mm
  on the same screen the Trace proposal fails 184 columns, where the circle needs 186. It never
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
* Bad, because the G176 rectangle standing up, 351 by 468 pixels, fails a column from 88: stricter
  than the circle by five columns, where the rectangle of the circle is one column early at most.
  The Trace square turned is the same square.

### Keep one window and record the gap

Each rule set keeps the one window it measures today, and the documented limit stays.

* Good, because it costs nothing.
* Bad, because columns of 93 to 117 pixels keep passing a stated WCAG run, and the gap is a missed
  hazard.
