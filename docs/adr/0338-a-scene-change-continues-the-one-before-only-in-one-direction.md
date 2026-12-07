---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent; martinfrancois settled on 2026-12-03 that evidence decides whether content fails"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A scene change continues the one before only in one direction

## Context and Problem Statement

Rule 2 of the NHK/JBA guideline, revised on 1 April 2020, limits two things to three a second:
strong-contrast inversions of the screen, and abrupt scene changes with a luminance change above
20%. [ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) counts
both as scene changes: a frame in which at least 80% of the pixels have a transition above
40 cd/m2, in either direction. A scene change took the direction of the larger part of its
pixels, and rising when the parts were equal. Scene changes in one direction merge into one run,
and more than three runs within one second fail.

[Issue 442](https://github.com/martinfrancois/seizurecheck/issues/442) shows what the tie costs.
In a picture whose bright and dark parts are equal in size and swap, as many pixels rise as fall
at every swap. Every swap was a rising scene change, all of them merged into one run, and rule 2
never failed. A 2 by 2 checkerboard over the whole 1920 by 1080 frame that inverts six times a
second passed. Rule 1 does not catch it, because each pixel changes six times a second, which is
three flashes. One column decided the verdict: two halves of 80 columns each that swap five times
in 0.8 s passed, and the same clip with 81 and 79 columns failed.

How does a scene change count when parts of the picture go up while others go down?

## Decision Drivers

* The guideline names the inversion as an event of its own, beside the scene change. Its text
  comes before a tool maker's reading
  ([ADR 0008](0008-standards-text-decides-over-harding.md)).
* A missed hazard is the worse error. No picture that failed may pass.
* Trace's `scene_30fps_0p1rl` set must keep its 12 of 12, and a fade in steps in one direction
  must stay one scene change, as ADR 0050 decided from that set.
* A new number needs a source. None of the sources gives a share of the frame that makes a
  change an inversion.
* The verdict must not turn on which of two equal parts the code looks at first.

## Considered Options

* Keep the direction of the larger part, with the tie going to rising
* A direction only with 80% of the frame in it, and an inversion otherwise
* An inversion from a new share of the frame in each direction
* Count every scene change, and merge only those in consecutive frames
* Count per pixel, with the limit lowered in a second that holds a scene change
* Remember for each pixel the direction of its last scene change

## Decision Outcome

Chosen option: "A direction only with 80% of the frame in it, and an inversion otherwise",
because it counts every inversion with the one share of the frame the rule already has, fails
everything that failed before, and keeps the 12 of 12 on Trace's set.

A frame is a scene change as before: at least 80% of its pixels have a transition above the
strength limit, in either direction. It has a direction when the pixels that go in that direction
are at least 80% of the frame by themselves. Otherwise it is an inversion. A scene change
continues the one before only when both have the same direction and less than one second lies
between them. An inversion continues no scene change, and no scene change continues an
inversion. The limit stays more than three runs within one second.

This narrows ADR 0050: its 80%, its strength limit and its limit of three stay. Its rule for the
direction, with the tie that goes to rising, is replaced.

### Consequences

* Good, because a picture that inverts more than three times a second over at least 80% of the
  frame fails rule 2 whatever share of it goes each way. The checkerboard, two halves and a split
  of two thirds and one third get the same verdict.
* Good, because every run that began before still begins. A scene change that the earlier rule
  gave another direction than the one before still starts a run, and one that it merged can now
  start one. No failure turns into a pass.
* Good, because a fade in steps over 80% of the frame or more stays one run.
* Bad, because a change in steps where more than 20% of the frame goes the other way now counts
  at each step. Four such steps within a second fail. No pixel of such a picture changes
  direction, so a count per pixel would pass it. The guideline does not say how such a picture
  counts. It limits abrupt scene changes to three a second and names no merging, so counting
  each step is its strict reading, taken here because a missed hazard is the worse error.
* Bad, because an inversion over less than 80% of the frame is still no scene change. That limit
  of ADR 0050 stays, with its row in [What a pass does not cover](../what-a-pass-does-not-cover.md).
* Neutral, because the versions stay at 1 until the first release
  ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)). The pinned results move
  without a new number.

### Confirmation

`crates/seizurecheck-core/tests/flash/nhk_jba/scene_changes.rs` holds the cases:
`a_fourth_inversion_with_equal_parts_within_the_second_fails`,
`an_inversion_counts_the_same_one_pixel_in_a_hundred_to_either_side_of_equal_halves`,
`four_swaps_a_second_fail_whatever_share_of_the_frame_goes_each_way` with its neighbours at
six and at three a second, `scene_changes_continue_one_another_only_with_80_percent_of_the_frame_in_one_direction`
on both sides of the 80% and with part of the frame still,
`both_directions_at_a_share_below_half_the_frame_make_an_inversion`,
`a_scene_change_in_one_direction_does_not_continue_an_inversion` and
`an_inversion_does_not_continue_a_scene_change_in_one_direction`.
`trace_scene::with_traces_threshold_rule_2_fails_exactly_the_videos_the_list_fails` in the same
directory keeps the 12 of 12.

## Pros and Cons of the Options

### Keep the direction of the larger part, with the tie going to rising

The rule of ADR 0050 as it was. A scene change is rising or falling by its larger part, and
equal parts count as rising.

* Good, because nothing changes.
* Bad, because a picture with equal parts that inverts passes at any rate, and one column more on
  one side fails it.

### A direction only with 80% of the frame in it, and an inversion otherwise

A scene change is rising or falling only when that direction alone reaches the 80% that make a
frame a scene change. Every other scene change is an inversion, which neither continues a run
nor lets the next scene change continue one.

* Good, because it adds no number. The 80% that says "most of the frame changed" also says "most
  of the frame went one way".
* Good, because it needs no memory per pixel: two counts per frame, which the scene-change stage
  has already.
* Good, because it is never more lenient than the rule it replaces. A caller of the library can
  set a share below half the frame, which both directions can then reach. Such a scene change is
  an inversion too, so that this holds for every share.
* Bad, because it counts each step of a change in steps in which more than a fifth of the frame
  goes the other way.

### An inversion from a new share of the frame in each direction

The issue's first proposal: a scene change in which both directions hold a large share, such as a
quarter of the frame each, starts a run.

* Good, because it names the inversion directly.
* Bad, because no source gives the share, so the rule would get a number that only this program
  has.
* Neutral, because the chosen option is this one with the share that the rule already has: an
  inversion is a scene change with more than 20% of the frame against the larger part, or less
  when part of the frame stays as it is.

### Count every scene change, and merge only those in consecutive frames

The issue's second proposal: each scene change is an event, and only a cut that takes two
frames merges.

* Good, because it is the plainest reading of the guideline's words.
* Bad, because a fade to white in four steps of more than 40 cd/m2 within a second would fail,
  where no part of the picture reverses. ADR 0050 measured that counting without alternation
  agrees with 9 of Trace's 12 scene videos, against 12 with it.

### Count per pixel, with the limit lowered in a second that holds a scene change

Harding FPA's published description of its Japan mode: transitions are counted per pixel, and
when one transition of the last second is a scene change, the allowed number drops from 6 to 3.

* Good, because a balanced inversion is an opposing transition at every pixel, so the fourth one
  within a second fails without any rule for the direction of a frame.
* Bad, because it limits more than the guideline does. Any second with one cut would allow only
  three transitions per pixel, so flashing that rule 1 allows would fail under rule 2 beside a
  single cut. The guideline counts scene changes and inversions, not transitions near a cut, and
  its text comes before Harding FPA's reading.
* Bad, because ADR 0050 measured the per-pixel model of rule 1 at 10 of Trace's 12 scene videos.
* Bad, because it needs a second count per pixel for one rule set.

### Remember for each pixel the direction of its last scene change

A scene change continues the one before when at least 80% of the frame goes the way it went
then, pixel by pixel.

* Good, because a change in steps where the parts of the picture go opposite ways, each part
  always in its own direction, stays one run.
* Bad, because it keeps a value per pixel for a case that only a constructed picture shows, and
  the strict reading of the guideline fails that picture.
* Neutral, because it gives the chosen option's result on every other case of the tests.

## More Information

The sources behind "an inversion is its own event":

* Rule 2 of the guideline, in the revision of 1 April 2020, names inversions of the screen with
  strong contrast before, and apart from, abrupt scene changes
  ([digest](../standards/nhk-jba-2020.md)).
* NHK's research laboratories described the instrument they built for the guideline in 1998
  ([ITE Technical Report 22(40)](https://www.jstage.jst.go.jp/article/itetr/22.40/0/22.40_1/_pdf/-char/ja),
  sections 4 and 5). It measures scene changes by the change of the mean luminance between
  fields, and inversions apart from them: at each of 525 samples of a field it multiplies the
  difference between two fields by the difference k fields later, for k from 1 to 13, and sums
  the products over the field. A rise followed by a fall at the same place gives a large negative
  sum (its Fig. 4). In a picture with equal parts that inverts, the mean luminance stays the same
  and every sample rises and then falls. The paper gives no thresholds, so it does not say at
  which rate the instrument flagged such a picture.
* Harding FPA's published reading lowers the allowed transitions from 6 to 3 when 80% of the
  image has a transition of 20 IRE or more, and it counts transitions per pixel
  ([flash measurement details](../research/flash-measurement-details.md)). Per pixel, each swap
  of a balanced picture opposes the one before.

Measured on 2026-12-07 with the command built in the release profile from this change, on
clips of 1920 by 1080 pixels at 24 frames per second, 4 s, black at code 16 and white at 235,
under NHK/JBA. "Before" is the command built from `main` at 22d3b6ab: issue 442 reports the two
whole-frame checkerboards and the two controls, and the two partial checkerboards come from a run
of 3 December 2026 for the same issue:

| Clip | Before | After |
| --- | --- | --- |
| 2 by 2 checkerboard over the whole frame, inverts every 6 frames, 4 a second | pass | fail, scene changes from 1 s |
| the same, every 4 frames, 6 a second | pass | fail, scene changes from 0.67 s |
| the same checkerboard over the left 85% of the frame, the rest mid grey, 4 a second | pass | fail, scene changes from 1 s |
| the same over the left 60% of the frame | pass | pass |
| whole frame black and white in turn, 4 changes a second | fail, scene changes from 1 s | the same |
| left two thirds and right third swap, 4 a second | fail, scene changes from 1 s | the same |

The 60% clip is the limit that stays: less than 80% of the frame changes, so no frame is a scene
change.

The recipes of the whole-frame checkerboards and the two controls are in issue 442. Look at this
decision again if the guideline or its makers publish how much of the screen an inversion
involves.
