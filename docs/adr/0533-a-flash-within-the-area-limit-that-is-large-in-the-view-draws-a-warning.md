---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A flash within the area limit that is large in the view draws a warning

## Context and Problem Statement

ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline allow any flash on up to a quarter of
the screen. Binnie et al. 2002 ([doi 10.5594/J15330](https://doi.org/10.5594/J15330)) support the
quarter with a model of the visual cortex that a flash reaches, on a 20-inch 4:3 set seen from 7
picture heights. There a quarter of the
picture covers 0.0068 sr. On a 16:9 screen seen from 3 picture heights it covers 0.049 sr, seven times
as much.

[Issue 555](https://github.com/martinfrancois/seizurecheck/issues/555) shows what follows. A flash on
10% of the frame, four times a second, passes all four rule sets, and covers three times the view
that the quarter was meant to allow. The verdict must follow the text. What does the report say?

## Decision Drivers

* A fail must trace to the text ([ADR 0008](0008-standards-text-decides-over-harding.md)), and the
  texts name a share of the screen.
* A threshold needs a published source first
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* It must follow the screen and the distance a user states
  ([ADR 0021](0021-viewing-condition-default-with-override.md)).
* A video says nothing about where a viewer looks.

## Considered Options

* Warn above 0.006 sr
* Warn above 43 square degrees, 0.0131 sr
* Weigh each pixel by its distance from the centre
* Fail instead of warn
* Leave it to the largest flash area of [ADR 0531](0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md)

## Decision Outcome

Chosen option: "Warn above 0.006 sr", because it is the one published number for this area. The
consensus of 2005 ([doi 10.1111/j.1528-1167.2005.31305.x](https://doi.org/10.1111/j.1528-1167.2005.31305.x))
gives it beside the quarter of the screen, and the Trace Center 2024 proposal fails from it on.

By the four-step procedure:

1. Published sources: 0.006 sr in the consensus of 2005, 22 square degrees or 0.0068 sr in the model
   of 2002. The lower one is a stated limit, the other a figure worked out from its screen.
2. and 3. We know of no analyser that publishes such an angle for these rule sets, and no video of the
   reference set decides it.
4. The strict reading of the two is the lower number.

* The rule holds for a rule set whose area limit is a share of the frame, for luminance and for red
  flashes. WCAG 2.3.1 and the Trace proposal measure an angle already.
* A frame counts when its flash area, the pixels over the flash limit's count, covers more than
  0.006 sr and is within the area limit. Such frames no more than a second apart make one warning,
  with the largest area and its clause, unless a failure or a warning of the relaxed tier lies between
  them. Frames in a row alone would give 62 warnings for the twelve minutes of *Tears of Steel* under
  ISO 9241-391, some of a single frame. By this rule they are 40.
* The angle is the area on the screen over the square of the distance. That holds in the middle of the
  view, the worst place for a flash, and is under 0.2% more than the angle of a disc of 0.006 sr.
* The screen and the distance are the stated ones. By default they are a 1920 by 1080 display at 3
  picture heights, the nearest distance of
  [ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md). There 0.006 sr are
  3.04% of a 16:9 frame. A video shown at a stated size takes the same distance in CSS pixels.
* For a stated range of distances
  ([ADR 0590](0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md))
  the distance is the nearest. A flash covers most of the view from there, so the range warns of what
  any distance in it warns of, and the angle in the report is the largest.
* A warning is left out when its frames overlap or touch a flash failure or a warning of the relaxed tier,
  which report the same flashing at its largest. Between two measurements of one file, two
  displays or the frames and the fields, it is left out when they overlap. In a time range it is also
  left out beside a use of the relaxed tier that broke its limit outside the range.
* The verdict stays, and so do the analysis versions.

This adds a fourth case to the three in
[ADR 0150](0150-a-warning-is-a-risk-the-text-names-without-a-limit-or-a-finding-the-check-cannot-judge.md):
the verdict passes through a share whose reason does not hold on the screen assumed. Near misses
still draw no warning.

[ADR 0472](0472-extended-flashing-counts-small-areas-over-the-count-limit.md) left open whether its
1.5% of the frame should follow the viewing condition. It stays a share of the frame, because it
reproduces what PEAT does with boxes of a frame. Its warning is about how long a flash lasts, and
this one about how large it is.

### Consequences

* Good, because a pass with a large flash says so, with a number that a user can check against their
  own screen.
* Good, because a user who states a small or distant screen gets no warning that does not hold there.
* Bad, because the frames between 0.006 sr and a quarter of the frame need the rectangle around the
  flash area, which the analysis skipped before.
* Bad, because the share is of the combined area. Scattered pixels that flicker can add up to it, and
  so can movement, which seizurecheck counts as flashing. Of 21 clips of ordinary footage that pass
  ITU-R BT.1702-3, 7 draw the warning. Above 0.0131 sr 5 still would.
* Bad, because a flash at the edge of the picture draws the warning like one in the middle, though it
  reaches less of the cortex.
* Bad, because a red flash that only the readings of gradual changes find draws none, and neither
  does a flash that moves over many places.
* Bad, because a short failure in one measurement takes away the whole joined warning of another, also
  the parts of it further away.

### Confirmation

`crates/seizurecheck-core/tests/flash/large_in_view.rs` holds the cases on both sides of 0.006 sr
under four viewing conditions, and a range of distances. `all6_batches_give_the_largest_flash_area_like_single_frames` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` compares the warnings of the batched analysis.
`a_flash_within_the_area_limit_that_is_large_in_the_view_draws_a_warning` in
`crates/seizurecheck-cli/tests/findings.rs` checks the reports.
`a_large_flash_in_the_view_goes_beside_a_failure_of_the_other_measurement` in
`crates/seizurecheck-report/tests/presentation.rs` holds the case of two measurements.

## Pros and Cons of the Options

### Warn above 0.006 sr

The solid angle the consensus of 2005 gives beside the quarter of the screen.

* Good, because it is published, for the same guidelines that brought the quarter.
* Bad, because at 3 picture heights a flash on 1/30 of the frame draws it.

### Warn above 43 square degrees, 0.0131 sr

A quarter of the largest screen the authors of 2002 considered, 60 inches at 5 picture heights.

* Good, because it warns less often.
* Bad, because the authors gave it as a higher risk, not as a limit.

### Weigh each pixel by its distance from the centre

A pixel near the middle of the view counts for more than one at its edge, as in the model of cortical area.

* Good, because it is closer to the model.
* Bad, because it needs the point a viewer looks at, which a video does not give.

### Fail instead of warn

A flash over 0.006 sr breaks the rule set although its share of the frame is within the limit.

* Good, because nobody overlooks a fail.
* Bad, because the texts say a quarter of the screen. A project of the Japanese Ministry of Internal
  Affairs and Communications scaled the limit to the screen
  ([Morita 2007](https://home.jeita.or.jp/device/lirec/symposium/lcd_2007/doc/4C_morita070309.pdf)), and
  the guideline kept the quarter.

### Leave it to the largest flash area of ADR 0531

The reports give the share of the frame alone, and the reader works out its size in the view.

* Good, because it needs nothing new.
* Bad, because a share of the frame does not say how large the flash is for the viewer.
