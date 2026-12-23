---
status: superseded by [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)
date: 2026-12-23
decision-makers: ["implementing coding agent proposes; martinfrancois accepts by merging, and approves the change of verdicts on its own"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A moving flash is counted by linking changes that overlap

Superseded by [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md), which builds the count and also links
the changes of the whole frame, so that an object in pieces is found.

## Context and Problem Statement

A patch over 30% of the frame that flashes 7.5 times a second fails where it stands still. When it
moves its own width in ten frames, it passes, because no pixel sees more than six transitions
([issue 300](https://github.com/martinfrancois/seizurecheck/issues/300)). Two histories give exactly
these frames: a patch that flashes, and a sheet with bands that slides past under steady light. What
verdict should those frames get, and which count gives it without failing areas that are lit in turn,
which pass today on the authority of Trace's lists
([ADR 0045](0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md))?

## Decision Drivers

* The same frames get the same verdict.
* No failure of today turns into a pass.
* Trace's recorded verdicts, areas lit in turn, steady objects that move, ordinary pans and the
  harmless clips keep their results.
* Exactly 25% of the frame passes, so a second count may not measure an area larger than it is.
* A number needs a source or a measurement that fixes it
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).

## Considered Options

* Keep today's count alone
* Add a count that follows the motion
* Add a count on the mean of a region
* Add both
* Add a count that links changes that overlap

## Decision Outcome

Chosen option: "Add a count that links changes that overlap", because it is the only one that finds
both kinds of moving flash and passes areas lit in turn that pass today.

**The frames of issue 300 fail.** Each change covers 30% of the screen at once, and more than three
flashes follow within a second. The rule texts limit those two things, and none asks that each
change hit the same pixels. The ISO text was not at hand, only this project's digest of it. Trace's
lists pass areas lit in turn that share at most 37% of the smaller area. Two successive changes of
this patch share 70% or more. Harding FPA counts each pixel after it has compensated for motion, but does
not publish how it finds the motion, so its method points neither way. Two short searches found no study of a flash that moves
over the retina. With no published source to decide, the stricter reading applies. What made the frames,
a lamp or a sliding sheet, does not reach the eye and has no part in the verdict.

**The count.** It is added to today's, for luminance and for red:

1. At each frame, pixels that touch and change in the same direction by the critical difference form
   one area. The change may take up to 66 ms. A change in the same direction within 70 ms that overlaps by
   more than half is the same change, and the larger of the two areas counts. Areas under 0.05% of the
   frame are dropped.
2. An area continues an area that changed the other way in the last second when more than half of each
   lies in the other. Of several, the one with the most changes behind it counts, then the newest.
3. A row with more changes in a second than the rule set allows is over the count. Its area is the
   smallest among its changes, and rows over the count at the same time add up. In the smaller field of
   WCAG and the Trace proposal, it is the part of the newest change inside the field.
4. A rule set fails when that area reaches its area limit in the way it does today, so exactly 25% of the
   frame passes. The Trace proposal keeps its condition that the area changes within 20 ms
   ([ADR 0046](0046-trace-2024-admits-transitions-through-a-synchrony-gate.md)).

**Why more than half.** Over 40% a generated fast pan over blocks newly fails WCAG. Over 60% misses
objects that move 80 pixels a frame. Of the three shares measured, half is the strictest that keeps every
result of the moving objects under steady light, the pans and the areas lit in turn.

The 0.05% and the 70 ms are choices of the measuring program that no source or comparison fixes. The change
that builds the count has to settle them.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1
for the two limits and for areas lit in turn, step 3 for the share of a half. The measurements are in
[A flash that moves](../research/a-flash-that-moves.md).

This record changes no verdict. The change needs martinfrancois's approval, then a failing test and an
OpenSpec change. Until then a moving flash passes, and every report names it as not checked
([ADR 0159](0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)).

### Consequences

* Good, because an object that stays visible and one that vanishes are found by one rule, with no
  estimate of the motion.
* Good, because an area lit in turn and a moving patch are told apart by a number a reader can check
  on two frames.
* Bad, because an object that moves half its width or more from its last lit frame to its next one
  still passes, and a textured one that stays visible can pass from 42%. The gap gets smaller and does
  not close.
* Bad, because an object seen in pieces, such as behind bars, is measured piece by piece and can still
  pass the limits of the whole frame.
* Bad, because an object that covers just under 25% of the frame newly fails when it flashes from white to
  black on grey: the strip it uncovers changes at the same time and counts.
* Neutral, because areas lit in turn that share more than half count as one moving flash. The frames are
  the same.
* Bad, because small objects that move fast still pass WCAG and the Trace proposal for the same
  reason.
* Bad, because a sheet that slides past under steady light fails when its frames equal those of a
  flash. That follows from the first driver.
* Neutral, because the cost in time has not been measured inside seizurecheck.

### Confirmation

When it is built, tests must hold: the two histories of issue 300 with one verdict, a visible and a
vanishing object, areas lit in turn that share 40%, a moving object that covers 24.8% and one that
covers 26% of the frame, and a steady object that moves. The 792 recorded verdicts of Trace's videos
and the results of the real footage must not change.

## Pros and Cons of the Options

Failures added are for ITU-R, on the generated scenes that pass today.

### Keep today's count alone

Each pixel counts its own changes, and a moving flash stays named as not checked.

* Good, because it costs nothing and fails nothing new.
* Bad, because a flash over any area passes once it moves fast enough.

### Add a count that follows the motion

Blocks are matched from frame to frame, and changes are counted along the path.

* Good, because it finds 14 of 29 scenes with a visible object, and small fast ones under WCAG.
* Bad, because it finds none of 28 with an object that vanishes. When it keeps going without a match it finds
  10 and fails six of Trace's verdicts that should pass.
* Bad, because a moving object that covers 24.0% of the frame reads as 28% and fails.

### Add a count on the mean of a region

Today's count also runs on the mean luminance of a box of 192 or 384 pixels.

* Good, because it adds no failure on Trace's verdicts.
* Bad, because at 384 pixels it finds 8 of 29 and 11 of 28 and fails seven of eight scenes with lights
  in turn. At 192 pixels it still fails three of them and finds 4 and 3.

### Add both

A video fails when either of the two counts above fails, here with the box of 384 pixels.

* Good, because it finds 15 of 29 and 11 of 28.
* Bad, because it has the false failures of both.

### Add a count that links changes that overlap

Areas that change at once are linked from one change to the next by how much they overlap.

* Good, because it finds 12 of 29 and 16 of 28 and fails no moving object under
  steady light, no pan and no lights in turn.
* Good, because it adds no failure on Trace's 792 verdicts or on the footage. One of the 792 passes only when
  it is measured pixel by pixel.
* Good, because it measures what changes at once: on black, an object that covers 24.8% passes and one that
  covers 26% fails.
* Bad, because it finds fewer fast or partly hidden visible objects than following does.

## More Information

* [Issue 851](https://github.com/martinfrancois/seizurecheck/issues/851) asks for a warning, not a
  verdict. It can use the same measurements.
* What would reopen this record: a text that says where successive flashes must lie, a Trace list with
  areas that share more than half, or harmless footage that the count fails.
