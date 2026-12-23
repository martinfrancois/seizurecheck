---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent; martinfrancois settled on 2026-12-03 that evidence decides whether content fails"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An inversion counts however long it takes

## Context and Problem Statement

Rule 2 of the NHK/JBA guideline, revised on 1 April 2020, limits two things to three a second:
inversions of the screen with strong contrast, and abrupt scene changes with a luminance change
above 20%. [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
dropped the 66 ms of a transition for the flash rules of the guideline and kept it for rule 2,
because a scene change is a cut. That kept it for inversions too.

[Issue 869](https://github.com/martinfrancois/seizurecheck/issues/869) shows the result. A
checkerboard over the whole frame swaps its light and dark squares every 6 frames at 24 frames per
second, four times a second. In one step from black to 42.45 cd/m2 it fails. In two steps 125 ms
apart, over 20.92 cd/m2, it passes. So does a swap over the wider range up to 111.67 cd/m2 in three
steps 83 ms apart. Rule 1 doesn't catch them, because four changes of a pixel are two flashes.

Does an inversion have to be as abrupt as a scene change?

## Decision Drivers

* What the text says comes first (step 1 of the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md)).
* A missed hazard is the worse error. No video that failed may pass.
* A slow change in one direction must stay no scene change. ADR 0325 measured that counting every
  scene change between turning points fails `f01f026` and `f05f024` of Trace's `scene_30fps_0p1rl`,
  which the list passes: 41 cd/m2 in one direction, in two steps 167 ms apart.
* Dissolves between different pictures are ordinary footage.
* A new number needs a source.

## Considered Options

* Keep the 66 ms for inversions
* Count an inversion that undoes the change of the picture before it, however long it takes
* Count every slow change in which neither direction is 80% of the frame
* Count every scene change between turning points
* Give inversions a longer limit of time

## Decision Outcome

Chosen option: "Count an inversion that undoes the change of the picture before it, however long it
takes", because the text asks for an abrupt change of a scene change and not of an inversion, and
because undoing the change before is what sets an inversion apart from a new picture.

* A frame can hold a slow change of the picture when at least 80% of its pixels pass the strength
  limit of rule 2 there, each measured from its last turning point, as the flash rules measure it.
* The change goes on while at least 80% of the frame goes the same way, pixel by pixel, as it has
  gone since the change began. It is one change, at its first such frame.
* It is an inversion when at least 80% of the frame goes the other way than in the change before it,
  pixel by pixel, and neither direction is 80% of the frame by itself.
* An inversion counts with the scene changes, in one count, and begins a run of its own
  ([ADR 0338](0338-a-scene-change-continues-the-one-before-only-in-one-direction.md)). A slow change
  that it undoes counts as well, at its own time, unless one direction is 80% of the frame. The
  first swap of a checkerboard is as much an inversion as the second, and only the second shows it.
* A scene change within 66 ms counts as before, whether it is an inversion or not. A scene
  change that is a part of a slow change, with no pause as long as 66 ms before it, is one change with
  it and counts once, at the first frame of the slow change. A scene change after such a pause is a
  change of its own. The limit stays more than three runs within one second.

The 80%, the strength and the limit of three are those of
[ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md). This narrows
ADR 0325, whose 66 ms stay for scene changes alone.

### Consequences

* Good, because a picture that inverts more than three times a second fails however long its swaps
  take, when at least 80% of the frame passes the strength at one frame of each.
* Good, because the scene changes alone still break the limit where they did, so no failure turns into
  a pass.
* Good, because a failure that slow inversions decide says so. The reading
  `an-inversion-counts-however-long-it-takes` is evaluated: without slow inversions the count is
  that of ADR 0338.
* Bad, because two different pictures that slowly take turns count as inversions where light and
  dark swap on 80% of the frame. For a viewer they are one.
* Bad, because a slow change over the whole frame in one direction and back is still no scene change,
  so four a second pass. Rule 1 counts them as two flashes.
* Bad, because a swap whose light parts and dark parts pass the strength at different frames, with
  less than 80% of the frame at any one, is not found.
* Bad, because below about 15 frames per second every frame lasts longer than 66 ms and so counts as
  a pause. A dissolve that passes the strength slowly at one frame and within one frame at the next
  counts twice there.
* Neutral, because the analysis keeps two bits per pixel for the last change of the picture, on
  frames with such a change alone. The turning points are those of the flash rules.

### Confirmation

`crates/seizurecheck-core/tests/flash/nhk_jba/slow_inversions.rs` holds the cases on both sides of
each limit, at seven frame rates and on every kind of content.
`all6_batches_count_slow_inversions_like_single_frames` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` checks that the batched analysis finds the
same. `the_nhk_jba_guideline_keeps_the_66_ms_for_scene_changes` in `tests/flash/slow_changes.rs` and
`trace_scene::with_traces_threshold_rule_2_fails_exactly_the_videos_the_list_fails` keep the 66 ms
of scene changes and the 12 of 12 on Trace's set.

## Pros and Cons of the Options

### Keep the 66 ms for inversions

An inversion is a scene change without a direction, found within 66 ms, as before.

* Good, because nothing changes.
* Bad, because the guideline gives the word abrupt to scene changes alone, and names inversions
  before them.
* Bad, because two blended steps in place of one turn a failure into a pass while every pixel still
  goes from black to 42 cd/m2 and back twice a second.

### Count an inversion that undoes the change of the picture before it, however long it takes

Each pixel keeps the direction it went in the last change of the picture. A later slow change counts
when most of the frame goes back.

* Good, because it takes the text's two terms apart and adds no number.
* Good, because a run of dissolves to new pictures doesn't count: about half the pixels of such a
  change go on the way they went.
* Bad, because it needs a direction per pixel, which ADR 0338 did not want to keep.

### Count every slow change in which neither direction is 80% of the frame

The inversion of ADR 0338 without its 66 ms.

* Good, because it needs no memory per pixel.
* Bad, because every slow dissolve between two unlike pictures would count, and the guideline limits
  a change of scene only when it is abrupt.
* Bad, because one long change passes the strength at many frames, and without the directions of the
  pixels each would count again.

### Count every scene change between turning points

Rule 2 reads the transitions the flash rules read.

* Bad, because ADR 0325 measured that it fails two videos of Trace's set that the list passes, and
  the text asks for an abrupt change.

### Give inversions a longer limit of time

An inversion counts when it takes at most some time longer than 66 ms.

* Bad, because no source gives the time. The count bounds it already: four inversions within a second
  leave each a third of a second at most.

## More Information

The sources:

* Rule 2 in the revision of 1 April 2020, and the second item of the text before the rules, name the
  inversion of the screen and the abrupt change of scene side by side. The word for abrupt stands
  with the change of scene ([digest](../standards/nhk-jba-2020.md)).
* NHK's research laboratories measured the two apart in 1998
  ([ITE Technical Report 22(40)](https://www.jstage.jst.go.jp/article/itetr/22.40/0/22.40_1/_pdf/-char/ja),
  sections 4 and 5). For inversions the instrument multiplies the difference between two fields by
  the difference up to 13 fields, about 217 ms, later. It looks for changes that are undone, as the
  chosen option does, and takes no 66 ms.
* Harding FPA's published description of its mode for Japan lowers the limit per pixel when 80% of
  the image has a transition of 20 IRE or more. It gives no time that a transition may take
  ([flash measurement details](../research/flash-measurement-details.md)).

Look at this decision again if the guideline or its makers publish how fast an inversion has to be.
