---
status: accepted
date: 2026-12-23
decision-makers: ["martinfrancois approved that a moving flash fails", "implementing coding agent chose how it is counted", "martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A flash that moves is counted over the whole frame

Narrowed by [ADR 0600](0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md): under the NHK/JBA
guideline, more than six changes a second pass only within every limit of the relaxed tier. Narrowed by
[ADR 0601](0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md): red transitions are linked too, in a count
of their own.

## Context and Problem Statement

[ADR 0462](0462-a-moving-flash-is-counted-by-linking-changes-that-overlap.md) decided that a flash on an
object that moves should fail, and proposed to link changes that overlap by more than half. Its measuring
program had two numbers that nothing fixes, a smallest area of 0.05% of the frame and 70 ms within which two
changes are one. It missed an object seen in pieces, such as one behind bars, and one that moves on while
it is hidden. How does seizurecheck count such a flash inside the analysis?

## Decision Drivers

* The frames of [issue 300](https://github.com/martinfrancois/seizurecheck/issues/300) fail, and the same
  frames get the same verdict.
* No failure of the count per pixel turns into a pass.
* Trace's recorded verdicts, areas lit in turn, steady objects that move, ordinary pans and the real footage
  keep their results.
* A number needs a source or a measurement that fixes it
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* The result is the same on every platform, on any number of threads and for a time range.

## Considered Options

* Link the changes of the whole frame and of its connected parts
* Link connected areas, as ADR 0462 proposed
* Follow the motion of the picture and count along it
* Keep the count per pixel alone and warn

## Decision Outcome

Chosen option: "Link the changes of the whole frame and of its connected parts", because it finds what
ADR 0462 finds, finds objects in pieces and objects that move while hidden as well, and needs neither of the
two numbers without a source.

The count is added to the count per pixel, for luminance and for every rule set:

1. **The changes of a frame.** The transitions are the ones the count per pixel uses. All that brighten in one
   frame are one change, and all that darken are another. Each connected part is a change of its own too. A
   change counts only when it is over the area limit by itself: of the frame, or of one window for WCAG and the
   Trace proposal.
2. **A slide is no flash.** A change does not count when the pixels that change the other way in the same frame
   are more than half as many. For a connected part, only the rectangle around it is asked. A picture that
   slides brightens about as much as it darkens.
3. **An edge on the move is no flash.** A change does not count when it is the last change in its direction moved on:
   it lies right beside that one, more than half of each lies in the other once the last one is moved by the way between
   their centres, they share at most half where they are, and nothing has changed back in the last one's place since. An
   object that flashes as a whole changes back before it changes beside its last place.
4. **What follows what.** A change goes on from an opposite one within the last second when more than half of
   each lies in the other. The earlier one is compared where it was, and where the object would be if it went
   on the way it moved while it was last shown.
5. **The limit.** A row of changes breaks the limit when it has more than the rule set's transition limit within
   one second. Its area is the smallest of its changes. Changes merge as in the count per pixel, and a change
   that goes on over several frames counts at the first
   ([ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)). A row leaves out no change that it
   could go through, so fast flashes merge. It stays over the limit for as long as enough of its changes lie in the
   window, as a pixel does.

A failure names this limit apart from the flash limit, and rests on the interpretation
`a-flash-that-moves-counts`. Where a failure of the count per pixel for luminance covers it from start to end, only that one
is reported, because it is about the same flashes. A flash that stands still and then moves away has both, and the second
one lasts to the end.

**Areas are exact on the whole frame.** Overlap and connection are read on cells of 8 by 8 pixels, and each
cell holds how many of its pixels change, so 25.0% of the frame passes and one column more fails. A window
is measured on the whole cells inside it. That can miss an area just over the limit of a window and never adds
to one. A frame with fewer than 64 pixels on its shorter side gets cells of 4, 2 or 1 pixels, so that a cell stays a
small part of it.

**Edges on the move.** A steady picture that slides changes a strip at each edge on every frame. Two edges that pass a
place in turn looked like an object that flashes and moves. The page on the measurements has 6,193 generated pans over
wide bars in which each place flashes less than 2.9 times a second. Without step 3, 388 of them fail WCAG and 344 the
Trace proposal by this count alone. With it 3 fail WCAG, each with places that flash about 2.7 times a second and each a
failure of the Trace proposal by the count per pixel. Step 3 costs none of the 204 scenes there, and none of the
1,500 objects there of 60 to 199 of 480 columns that flash over a pan. A first form of it asked only that neither change is twice as large as the other. It
lost flashes over a pan whose strips were about as large as the object. Two bounds on how long a movement holds were
tried before. They cleared a single object and none of these pans, and cost a flash that should fail.

**The two halves.** The share of a half in step 4 is the one ADR 0462 measured: 40% fails a pan that passes, 60%
misses objects that 50% finds. The half in step 2 says that a change counts when most of what changes goes its
way. Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1 for the
two limits and for areas lit in turn, step 3 for the halves.

### Consequences

* Good, because a flash on a moving object fails under every rule set, whether it stays visible, vanishes,
  is partly hidden or crosses a panning picture.
* Good, because no result of Trace's 346 videos changes, and no verdict of the real footage.
* Bad, because an object that moves half its width or more between two changes, in a way its last movement does
  not predict, still passes.
* Bad, because parts that are each under the area limit pass when they move and flash in opposite step, such as two
  small objects or the squares of a board that swap light and dark. As many pixels brighten as darken, which is what
  sliding looks like. They draw no warning either.
* Bad, because a pan over wide bars under steady light can fail WCAG while each place flashes a little less than three
  times a second. 3 of 6,193 generated pans do.
* Bad, because an object about as wide as the picture slides in one frame, and more than half as tall as the frame, can
  pass WCAG and the Trace proposal when it flashes over a fast pan. Its change has the shape of the pan's strip beside it.
* Bad, because a flash that opens and closes from one side can pass: an object whose left half lights before its right
  half and goes dark after it, while it moves. Its halves change beside each other as the edge of a slide does.
* Bad, because it reads luminance alone. A flash between a saturated red and an equally bright colour passes when
  it moves.
* Bad, because the NHK/JBA guideline holds a moving flash to the ten transitions of its relaxed tier alone. One of
  seven to ten strong transitions passes when it moves and fails where it stands still.
* Bad, because an object that covers just under a quarter of the frame fails when it turns from white to black on
  grey: the strip it uncovers changes at the same time and counts.
* Neutral, because lights that come on in turn fail once each shares more than half of the last. They give the
  frames of an object that moves.
* Good, because the warning of [ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md) still
  names a large flash that this count misses. Where the count finds it, the failure takes the warning's place.
* Neutral, because pixels in one cell are in the same place. Rows or dots finer than a cell that light in turn
  count as one area. They look like one to a viewer.
* Neutral, because a banded sheet that slides past under steady light fails when it gives the frames of a flash.

### Confirmation

`crates/seizurecheck-core/tests/flash/moving_flashes.rs` holds the two histories of issue 300, both sides of the
area limit, of the overlap and of the second at nine frame rates, and the controls. `time_range.rs` holds that a
time range gives the failures of the whole video. The unit tests of `crates/seizurecheck-core/src/flash/moving_count.rs`
hold both sides of the two halves of steps 2 and 3, two halves that flash in opposite step, a change that goes on over
two frames, and that nothing before two counting windows decides a frame. The digests of Trace's
videos and of the real footage hold that their results stay.

## Pros and Cons of the Options

Counts are for ITU-R on the generated scenes of [a flash that moves](../research/a-flash-that-moves.md) that the
count per pixel passes.

### Link the changes of the whole frame and of its connected parts

The chosen count, built into the analysis on its own transitions.

* Good, because it has no number of its own but the two halves and the cell.
* Good, because the pieces of one object add up, so an object behind bars is found.
* Bad, because it has to be computed once per rule set and frame that changes over a quarter of the picture.

### Link connected areas, as ADR 0462 proposed

Each connected area is linked by itself, and rows over the limit at the same time add up.

* Good, because two objects that flash apart from each other are told apart.
* Bad, because pieces of one object make short rows of their own, so an object behind bars reads as 9% of the frame
  instead of 30%.
* Bad, because it needs the smallest area and the 70 ms.

### Follow the motion of the picture and count along it

Blocks are matched from frame to frame, and transitions are counted along the path.

* Good, because it finds small fast objects that stay visible.
* Bad, because it finds none of 28 objects that vanish, and reads objects larger than they are.

### Keep the count per pixel alone and warn

The verdict stays, and a warning says that an object may flash.

* Good, because no verdict changes.
* Bad, because a video that flashes over a third of the frame seven times a second passes.

## More Information

* This record supersedes ADR 0462. The reading of the rule texts and the verdict for the frames of issue 300 are
  unchanged and stay there.
* What would reopen it: a text that says where successive flashes must lie, a Trace list with areas that share
  more than half, or harmless footage that the count fails.

martinfrancois accepted this decision on 2026-12-28.
