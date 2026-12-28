---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, for [issue 858](https://github.com/martinfrancois/seizurecheck/issues/858)", "martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A red flash that moves is counted over the whole frame

## Context and Problem Statement

[ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md) links the luminance changes of the whole
frame, so that a flash on an object that moves fails. A flash between a saturated red and an equally bright grey
changes no luminance. It failed all six rule sets where it stood still and passed all six when it moved
([issue 858](https://github.com/martinfrancois/seizurecheck/issues/858)). How does the count take in red?

## Decision Drivers

* Each of the six texts limits red flashes, and none names an exception for objects that move.
* A red object that moves without flashing passes.
* The result is the same frame by frame, in batches, on any number of threads and for a time range.
* Ordinary film takes no noticeably longer.

## Considered Options

* Link the red transitions in a count of their own
* Link luminance and red transitions in one count
* Warn of a red flash that may move

## Decision Outcome

Chosen option: "Link the red transitions in a count of their own", because it applies the steps of ADR 0465 to the
transitions that the red rule already counts, and red flashes stay apart from luminance flashes as in the count per
pixel ([ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)).

* **Transitions.** The count takes the red transitions that the count per pixel samples, each a change to or from
  a saturated red. A change to red is one direction and a change away from it the other.
* **Limits.** The area limit, the window, the transition limit and the merging of fast flashes are those of the red rule,
  which are those of luminance flashes ([ADR 0068](0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md)).
  The relaxed tier of the NHK/JBA guideline allows no red flash more, so the limit there is six changes too.
* **The two red definitions.** Each rule set keeps its own test of a saturated red and of how far the colours lie
  apart. The count reads the outcome and adds no test.
* **Content outside BT.709.** The red rule is read under two red tests there
  ([ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md)). Each test has a count
  of its own. A row does not go from a change under one test to a change under the other, as no run of a pixel does.
* **Findings.** The failure is one for a red flash with the limit of flashes that move and the clause of the red rule. It
  is left out where a failure for red flashes of single pixels lasts from its start to its end. It rests on
  `a-flash-that-moves-counts`.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1 for the limits,
and the stricter reading of ADR 0465 for linking changes in different places.

### Consequences

* Good, because the moving clip of issue 858 fails as the still one does, and the red object that only slides passes.
* Good, because a red object that slides turns as much of the picture red as it turns back, which ADR 0465 leaves out.
* Bad, because a flash that turns to or from red over several frames, too slowly for the sampled comparison, stays
  uncounted when it moves. Those readings date a change by its pixel alone and find it frames after it began.
* Bad, because the other limits of ADR 0465 hold for red too: long jumps, small parts in opposite step, halves that
  open and close from one side.
* Neutral, because the warning for a possible flash on a moving object still follows the luminance alone.

### Confirmation

`crates/seizurecheck-core/tests/flash/moving_red_flashes.rs` holds both sides of the count and of the area, a red object
that slides, red areas lit in turn, a red of BT.709 primaries alone on BT.2020 content, the rule sets with a window,
and equal results alone, together and on several threads.

## Pros and Cons of the Options

### Link the red transitions in a count of their own

A second row of changes for each red test, with the same steps.

* Good, because it adds no number.
* Bad, because the red transitions have to be summed by cell on frames that have some.

### Link luminance and red transitions in one count

A row can go from a luminance change to a red one.

* Bad, because no text adds the two kinds up, and the count per pixel keeps them apart.

### Warn of a red flash that may move

A warning in the way of [ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md).

* Good, because it can't fail a video.
* Bad, because a hazard over the limits of all six texts would still pass.

## More Information

* What would reopen it: footage known to be harmless that fails for a red flash that moves alone, or a text that says
  how red flashes on moving objects are judged.

martinfrancois accepted this decision on 2026-12-28.
