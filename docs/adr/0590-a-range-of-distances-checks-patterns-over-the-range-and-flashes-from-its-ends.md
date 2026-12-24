---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to implement the issues of the milestones up to 1.0.0"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A range of distances checks patterns over the range and flashes from its ends

Narrowed by [ADR 0574](0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md): the
memory estimates count the extra windows of a stated screen, those from the farthest distance too.

## Context and Problem Statement

[ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md) states a
viewing condition as one screen seen from one distance. Viewers of one screen often sit at several
distances, as in a cinema or in front of a shop window. The advice was to run the check at the
nearest and at the farthest distance.

For patterns that can miss a hazard
([issue 606](https://github.com/martinfrancois/seizurecheck/issues/606)). A stripe pair counts
between 0.41 and 18.5 cycles per degree
([ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)). A closer viewer sees every
stripe wider in degrees, so a pair can be too coarse from the nearest distance, too fine from the
farthest, and inside the band from a distance between them. Both runs then pass it. On a 480 by
270 mm picture of 1920 by 1080 pixels, still stripes of 20 pixels a pair pass from 100 mm and from
6 m and fail from 1 m.

The default already avoids this for its own distances: it takes the fine end of the band from 3
picture heights and the coarse end from 9
([ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md),
[ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md)).

How does a user state several distances, and from which of them are patterns and flashes measured?

## Decision Drivers

* A missed hazard is worse than a false rejection.
* A check of a range fails what a check of either of its ends fails. Otherwise a range would be a
  weaker check than the two runs it replaces.
* The value keeps the form of [ADR 0369](0369-a-screen-and-a-distance-are-stated-with-their-units.md):
  each length has its unit.
* One distance, the default and a size shown at keep their verdicts and their cost.

## Considered Options

* Patterns over the whole range, flash windows from both ends
* Patterns over the whole range, flash windows from the nearest distance alone
* Patterns over the whole range, flash windows from steps along the range
* Several distances as a list, each checked on its own

## Decision Outcome

Chosen option: "Patterns over the whole range, flash windows from both ends", because it closes the
gap for patterns at no cost, and for flashes it fails what a run at the nearest and a run at the
farthest distance fail, with the windows the rule sets already have.

How it works:

- `--distance` takes one length, or the nearest and the farthest joined by two points, such as
  `50cm..150cm` or `50cm..1.5m`. Each end has its own unit. A range with one end missing, with equal
  ends or with the farthest first is refused with the value to write instead.
- The fine end of the pattern band comes from the nearest distance and the coarse end from the
  farthest. A pair counts when it is in the band from any distance of the range. For a screen
  stated by its diagonal the coarse end comes from the farthest distance on the 16:9 screen turned
  the other way
  ([ADR 0442](0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md)).
- WCAG and the Trace proposal measure each window of a stated screen, the rule set's own and the
  rectangles of
  [ADR 0445](0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md), from the
  nearest and from the farthest distance. A frame fails when it fails in any of them.
- Each window takes its angles from its own distance: the 0.1 degree of WCAG's fine patterns and
  the box of 0.2 degree in which their rises and falls balance. So the check from the farthest
  distance is the one a run at that distance makes. The angles of the nearest distance would not be
  the strict side for it: bars of 3 pixels that reverse, on the frame below, balance in the box of
  6 pixels a side from 1800 mm and pass there, and fail from 2600 mm, where the box is 9 pixels a
  side and holds three bars.
- A result names the interpretations `pattern-band-over-a-range-of-distances` and
  `flash-windows-from-both-ends-of-a-range`. A pattern failure gives its stripe period in cycles
  per degree from both ends.
- The JSON report keeps `viewing_distance_mm` for the one distance or the nearest and adds
  `farthest_viewing_distance_mm`, null for one distance. `schema_version` is 4.0.

This narrows ADR 0070: a stated viewing condition can have a range of distances in place of one.

The nearest distance gives the smallest windows, which ADR 0369 takes as the stricter ones. For
one flashing area that holds. For several it need not: two areas can be too far apart for one
small window and together fill a quarter of a larger one. Measured on a frame of 1000 by 1000 pixels
shown on 1000 by 1000 mm, two flashing columns of 65 pixels, 288 pixels apart, pass WCAG and the
Trace proposal from 2000 mm and fail both from 2400 mm.

### Consequences

* Good, because a pattern found only between the two ends fails.
* Good, because one run replaces two or more, and for patterns it is stricter than any number of
  runs at single distances of the range.
* Bad, because a range is no single viewer. A fine pattern can fail for the nearest viewer and a
  coarse one for the farthest. The two figures of a stripe period show which.
* Bad, because a flash can fail only from a distance between the ends. The two columns above pass
  the range from 2000 to 4000 mm, since a window from 4000 mm needs more flashing pixels than both
  hold. The row "A range of viewing distances" of
  [What a pass does not cover](../what-a-pass-does-not-cover.md) names this, and a run at a distance
  between the ends shows it.
* Bad, because a range searches twice as many windows as one distance, four for WCAG and six for the
  Trace proposal. Runs without a range are not affected.
* Bad, because WCAG also filters fine patterns once for each end whose angles round to other
  numbers of pixels, and counts what is left on its own.
* Bad, because the extra windows take memory. The release program with `--screen 480x270mm`, 4
  threads and `--memory 3200MB` peaked on `big-buck-bunny-meadow-1080p60.mp4` at 394 MiB for WCAG
  from 65 cm and 531 MiB from 45 to 65 cm, at 457 and 906 MiB for the Trace proposal, and at 2,237
  and 2,697 MiB for all six rule sets. These peaks were measured with this change on top of
  the commit "date gentle flashing from its first change in batches at every width", before it was
  moved onto later changes. The memory estimate of the command counts no extra window of a stated
  screen, with or without a range
  ([issue 825](https://github.com/martinfrancois/seizurecheck/issues/825)).
* Neutral, because no analysis version goes up: no viewing condition that could be stated before
  gives another verdict.

### Confirmation

- `a_range_finds_a_pattern_that_its_two_ends_miss` in
  `crates/seizurecheck-core/tests/pattern/distance_range.rs` has the stripes of 20 pixels a pair.
- `a_range_of_distances_fails_a_flash_that_only_its_farthest_end_fails`,
  `a_range_of_distances_fails_fine_bars_that_only_its_farthest_end_fails`,
  `a_range_of_distances_measures_no_window_between_its_ends` and
  `a_range_of_distances_measures_the_windows_of_both_ends` in
  `crates/seizurecheck-core/tests/flash/stated_viewing.rs` have the two columns and the windows.
- `a_range_of_distances_takes_its_fine_end_from_the_nearest_and_its_coarse_end_from_the_farthest`
  in `crates/seizurecheck-core/src/pattern/band.rs` pins the band of a range.
- The unit tests of `crates/seizurecheck-cli/src/quantity.rs` hold the form of a range and each
  refusal.

## Pros and Cons of the Options

### Patterns over the whole range, flash windows from both ends

One option value holds both ends. The pattern band spans them, and the area limits are measured in
the windows of the nearest and of the farthest viewer.

* Good, because a range fails what either end fails on its own.
* Good, because the windows join the check as the other windows of a stated screen do.
* Bad, because the window searches of WCAG and the Trace proposal double.
* Bad, because a flash that fails only between the ends still passes.

### Patterns over the whole range, flash windows from the nearest distance alone

The same option and band, with the flash windows of the closest viewer only, as the default has one
window for flashes and a range of distances for patterns.

* Good, because a range costs no more than one distance.
* Good, because for one flashing area the smallest window is the strictest.
* Bad, because the two columns above fail a run from 2400 mm and would pass the range from 2000 to
  2400 mm, so a user who moves from two runs to one would lose a failure.

### Patterns over the whole range, flash windows from steps along the range

The windows are also measured from distances between the ends, for example every 20% farther.

* Good, because it finds more of the flashes that fail only between the ends.
* Bad, because no number of steps finds all of them: each window size has layouts that only it
  fails.
* Bad, because each step costs as many window searches as a whole run at one distance. From 50 to
  150 cm at 20% a step that is eight distances.

### Several distances as a list, each checked on its own

The option takes `50cm,100cm,150cm` and the report gives a result for each.

* Good, because each result describes one viewer.
* Bad, because it costs a check for each distance and still misses a pattern between two of them,
  which is the problem of the issue.
* Bad, because the report would need a verdict per distance.

## More Information

The coarse end of the band is 45 times its fine end, `18.5 / 0.41`, and 49 times along a scan line,
where the coarse end is widened. A pattern of one stripe width can hide between two runs only when
the farther distance is more than that many times the nearer one, such as a shop window seen from
20 cm and from 10 m. For closer ends the range finds what the two runs find together.

Look at this decision again when a report shows a real video that fails only from a distance
between the ends.
