---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pass says how large a flash came within the area limit

## Context and Problem Statement

[ADR 0150](0150-a-warning-is-a-risk-the-text-names-without-a-limit-or-a-finding-the-check-cannot-judge.md)
gives no warning for a count or an area close to its limit, and sends the reader to the transition
count over the whole video. That count holds a transition only where the area limit is met. So a
flash under the area limit left no number at all.

[Issue 448](https://github.com/martinfrancois/seizurecheck/issues/448) shows it. A white box over
23.98% of the frame, black for two frames and white for two at 25 frames per second, passes
ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline. Their reports read like those of a
still picture. A crop or a tone mapping later in the chain can take the box over 25%. How does a
reader learn that the pass was close?

## Decision Drivers

* A reader must not have to learn a threshold that no text and no measurement supports (ADR 0150).
* The number must be the one the verdict compares with the limit, so that the two never disagree.
* A video without a flash must not get a line about one.
* The analysis of a feature film must not take longer.

## Considered Options

* Give the largest flash area that stayed within the limit, and when
* Warn from some share of the limit on
* Give the flash area of every frame
* Give the area for the window of WCAG 2.3.1 as well

## Decision Outcome

Chosen option: "Give the largest flash area that stayed within the limit, and when", because it is a
measured number next to its limit and leaves the judgement to the reader.

* The flash area is the one of the verdict: the pixels of one frame with more transitions within the
  last second than the flash limit allows. Of the frames with the largest area, the first gives the
  time.
* Each kind of flash has its own. A kind with a failure has none, because its failures give larger
  areas. Neither have luminance flashes once one of them used the relaxed tier, whose warning gives
  the area of that one. That is so for a flash that moves too, whose pixels can stay within the limit
  ([ADR 0600](0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md)). With a time
  range, a use of the tier can break a limit only in the margin around the range. Then the range passes,
  without the warning of the tier.
* The JSON report gives it in `largest_flash_areas`. The value is null for a rule set that does not
  measure it, so that an empty list never reads as "nothing came close" there. The schema says which
  flashes the list leaves out, and where their area is. The HTML report gives one sentence per kind.
  The summary gives one row per kind for a rule set that passes.
* The highest count over the area limit is in `transition_counts` and under the count chart already.
  The summary leaves it there: most films reach some count, and a row for each would hide the
  failures.

This narrows ADR 0150: near misses still draw no warning, and an area close to its limit now shows in
the numbers, as a count does.

### Consequences

* Good, because the box of issue 448 reads "largest luminance flash area: 24% of the frame (limit
  25%)" with its time.
* Good, because grain does not widen the area: a pixel counts only with its own transitions.
* Good, because it takes no work per pixel. The pixels over the count are known at every frame.
* Bad, because WCAG 2.3.1 and the Trace Center 2024 proposal give null. The first measures the area
  in a window, and the largest one in any window is known only where it fails. The second fails for
  any pixel over the count, so its flash area has no limit to come close to.
* Bad, because one use of the relaxed tier also hides a luminance flash that came close to the limit at
  another time. The warning gives only the area of the flash that used the tier.
* Bad, because a red flash that only the readings of gradual changes find is not included. Its area is
  kept only where it fails. So the area of red flashes can be larger than given, or missing.

### Confirmation

`crates/seizurecheck-core/tests/flash/largest_area.rs` holds the cases on both sides of the limits.
`all6_batches_give_the_largest_flash_area_like_single_frames` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` checks the batched analysis.
`a_pass_says_how_large_a_flash_came_within_the_area_limit` in
`crates/seizurecheck-cli/tests/findings.rs` checks the three outputs.

## Pros and Cons of the Options

### Give the largest flash area that stayed within the limit, and when

One number per kind of flash, with the frame that reached it.

* Good, because it needs no threshold.
* Bad, because a flash of a few pixels gets a line as well.

### Warn from some share of the limit on

A caution from, say, 20% of the frame on, as other analysers show one below their limits.

* Good, because a reader sees it at once.
* Bad, because no text gives the share. ADR 0150 rejected it for that reason.

### Give the flash area of every frame

A series over time, as EA IRIS and psv write it.

* Good, because a reader sees every close moment, not only the closest.
* Bad, because it makes the report grow with the video. It can follow if users ask for it.

### Give the area for the window of WCAG 2.3.1 as well

Each pass under WCAG 2.3.1 would name the largest share of its 341 by 256 pixel window too.

* Good, because it covers a fifth rule set.
* Bad, because every frame with enough flashing pixels would need a search over all windows, which
  the analysis now does only where a window can fail.

## More Information

Harding FPA names a caution for flashing that breaks the rate and strength limits over less than a
quarter of the screen ([its guide to the results](https://www.hardingfpa.com), questions 4 and 5).
[ADR 0533](0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md)
warns where such an area is still large for the viewer. That is about the hazard, not about the
margin.
