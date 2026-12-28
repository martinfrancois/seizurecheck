---
status: accepted
date: 2026-12-25
decision-makers: ["implementing coding agent; martinfrancois settled on 2026-12-03 that evidence decides whether content fails", "martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Red transitions are counted a second time without starting again

## Context and Problem Statement

[ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md) counts red
transitions between turning points of each pixel's red share R/(R + G + B), and
[ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md) does
so for the four broadcast rule sets. [Issue 374](https://github.com/martinfrancois/seizurecheck/issues/374)
is a flash that this reading passes. The whole frame goes through four colours at 120 frames per
second in legs of 8 frames, 3.75 cycles a second:

| Leg | Distance in u'v' | Red transition |
| --- | ---: | --- |
| red (255, 0, 90) to magenta (255, 0, 248) | 0.1876 | no, too close |
| magenta to red (255, 93, 0) | 0.2060 | yes, to a red |
| second red to yellow (143, 143, 0) | 0.1650 | no, too close |
| yellow to the first red | 0.2287 | yes, to a red |

The first red has a share of 0.907 and the second one of 0.901. Magenta and yellow are no saturated
reds. The relative luminance stays between 0.22 and 0.29, so no luminance rule catches the video.
Neighbouring turns give transitions to a red only, and transitions in one direction don't add up.
But the first red and the yellow are 0.2287 apart in both directions.

The count misses the way from the first red to the yellow because of one rule of ADR 0291. The second
red is a red transition from the magenta and not from the first red. There the sequence starts again,
and the first red is forgotten.

What does a reversal that is no red transition do to the turning point before it?

## Decision Drivers

* What the text says comes first (step 1 of the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md)).
* A missed hazard is the worse error. No video that failed may pass.
* Harmless footage passes: a hold, one fade, six changes in a second, compression noise at the edge of
  the saturated reds.
* A new number needs a source.
* Most pixels of a video are never red. The count may not cost them anything.

## Considered Options

* Count a second time without starting again
* Never start again, in place of the count of ADR 0291
* Keep the highest red since the last fall as a third colour
* Also measure from the colour that completed the last transition
* Compare every colour since the last transition

## Decision Outcome

Chosen option: "Count a second time without starting again", because it fails the cycle in both
directions, keeps every failure of the count before it, and follows only the pixels where the two
counts differ.

* The count of ADR 0291 is the *reading with breaks*. The new one is the *unbroken reading*.
* Under the unbroken reading, a red transition runs from the colour of highest share since the last
  transition to a red, or of lowest share since the last transition from a red, to the first colour on
  the other side of the saturated-red test that is more than 0.2 from it. A reversal that is no red
  transition changes nothing.
* Before the first transition of a pixel, and after a frame without light, both readings are the same.
* The two readings count apart, each with the count of ADR 0291, and the larger count decides. They
  don't add up.
* WCAG, ITU-R, Ofcom, ISO 9241-391 and NHK/JBA count this way. The Trace Center 2024 proposal states a
  limit of 66 ms for a transition and has no turning points.
* Reports keep the names `red-transitions-run-between-turning-points` and, for WCAG,
  `red-transition-within-66-ms`. Both texts state both readings.

This narrows ADR 0291 and
[ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): one of the
two paths ADR 0291 let pass now fails.

### What the texts say

* ISO 9241-391:2016, 5.2.3, counts changes between a saturated red, with a share of 0.8 or more, and a
  colour more than 0.2 away in u'v'. The first red and the yellow are such a pair in both directions.
* ITU-R BT.1702-3, Annex 1, and Ofcom Annex 1 name a change to or from a saturated red as a risk by
  itself. They give no distance.
* WCAG 2.2 takes a flash as opposing changes between neighbouring peaks and valleys of a plot. It
  doesn't say what a reversal does that is too small to be a transition.
* The NHK/JBA guideline names vivid red and defines neither a share nor a distance
  ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)).

### What speaks against it

An expert could argue against three points. Each stays as decided, for the reason given.

* **WCAG leaves the case open and the video fails.** The second red is a peak of its own, so the first
  red and the yellow are no neighbouring peak and valley, and a strict reader could pass the cycle.
  But the plot has a peak at the second red only if a dip of any size makes one. ADR 0235 and ADR 0291
  already read a smaller dip as no turning point, and the flash is there for a viewer: red and yellow
  0.2287 apart, 3.75 times a second.
* **The distance of 0.2 also applies to ITU-R and Ofcom, whose texts name none.** By the letter, all
  four legs change to or from a saturated red. That is two flashes a cycle, and the cycle would be over
  the limit from 1.5 cycles a second on. Without a distance, though, two nearly equal colours on both
  sides of the edge would be a flash, and warm pictures with noise would fail. ISO is the one text that
  says how large the change must be, so its distance stays.
* **Legs of 10 frames at 120 frames per second pass.** That is three cycles a second, so six transitions
  that alternate, which is the limit. By the letter of ITU-R and Ofcom there are six flashes a second
  there. This follows from the distance above.

### Consequences

* Good, because the cycle fails under the five rule sets in both directions, at each of nine frame rates
  from 23.976 to 120, wherever thirteen legs fit in less than a second. With legs one frame longer it
  passes.
* Good, because no video that failed can pass: the count of ADR 0291 runs unchanged.
* Good, because frames without a pixel that starts again cost one test of an empty list.
* Bad, because a flash whose farthest red isn't the peak of its share still passes. The path from the
  yellow (59, 52, 0) to the red (128, 0, 64), on to the red (96, 32, 0) and back passes at 3.75 cycles
  a second. [What a pass does not cover](../what-a-pass-does-not-cover.md#gradual-red-flashes) lists it, and
  [issue 1014](https://github.com/martinfrancois/seizurecheck/issues/1014) tracks it.
* Bad, because a pixel can hold a second state, and a count can hold a second set of histories
  ([ADR 0570](0570-pixels-that-turned-together-share-one-red-history.md)). When the cycle fills
  a frame of 1920 by 1080 pixels, WCAG alone holds 627 MiB on four threads instead of 409, and all six rule
  sets 989 MiB instead of 702. The peaks stay below the second estimates of
  [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md), and also
  below the peaks these estimates rest on.

### Confirmation

Run `cargo test -p seizurecheck-core --test flash -- red`.
`a_gradual_red_flash_whose_share_turns_four_times_a_cycle_fails` and
`a_red_flash_through_four_colours_counts_when_thirteen_legs_fit_a_second` hold the reading.
The tests named `the_analysis_agrees_with_a_plain_one_on_*` follow every pixel under both readings with
plain lists and compare the counts after every frame and every batch.

## Pros and Cons of the Options

### Count a second time without starting again

Follow the red share a second time without the rule that starts the sequence again, and take the larger
of the two counts.

* Good, because a reversal that is no red transition does the same in both directions, however many
  there are.
* Good, because the two readings agree until a pixel starts again, so only those pixels need a second
  state.
* Bad, because it is a second count, with code of its own for the pixels it follows.

### Never start again, in place of the count of ADR 0291

The same reading, as the only one.

* Good, because a pixel holds one state and a count one set of histories.
* Bad, because videos that fail would pass. ADR 0291 describes a flash after a red of higher share that
  this reading never counts, since its yellow is less than 0.2 from that red.

### Keep the highest red since the last fall as a third colour

The proposal in the issue: hold the first red next to the two colours ADR 0291 keeps, and measure the
fall from it too.

* Good, because the state grows by one colour.
* Bad, because it doesn't fail the cycle. In a model of one pixel the longest sequence stayed at 3
  transitions, because the sequence starts again in the next cycle.

### Also measure from the colour that completed the last transition

The unbroken reading, with one colour more: a transition may also start at the colour where the last
one ended.

* Good, because it fails the path from the yellow over the two reds as well. In the model 179,470 of
  800,000 random clips failed, against 176,827 with the chosen reading and 176,495 before.
* Bad, because that colour is no turning point of the share, so WCAG's text supports it less.
* Bad, because the check that spares Ofcom and ISO most of the red work
  ([ADR 0403](0403-lazy-red-share-certification-for-whole-frame-cohorts.md)) drops every colour that a
  later one has passed. It would have to keep them all, and its cost would grow with the square of the
  changes in a second.

### Compare every colour since the last transition

Keep every colour a pixel showed since its last transition and compare each new colour with all of them.

* Good, because no path is missed. In the model 182,484 of the 800,000 clips failed.
* Bad, because the number of colours has no limit, which is why ADR 0291 rejected it.

## More Information

Measured on 25 and 26 December 2026 against the analysis of version 0.7.0:

* **Real footage.** All 37 files checked give the same verdicts, failures and warnings, among them
  *Tears of Steel* and the four other files that flash. Only the analysis versions and the text of the
  interpretation differ.
* **Every way of analysis.** No difference to the plain analysis on 100 random clips of varied scenes and
  800 of colours that turn around the edge of red, and none between the ways on 700 more.
* **Instructions under all six rule sets.** A film of 240 frames +0.004%, flashing red -0.14%, flashing
  0.00% and a pan 0.00%.
* **Peak memory.** Bytes per pixel as in ADR 0576, on the full-frame cycle at 60 frames per second with
  `--memory 1300MB`, for all six rule sets 2700 MB. The highest of one, four and 24 threads:

| Rule set | Bytes per pixel | Peak its second estimate rests on |
| --- | ---: | ---: |
| WCAG 2.3.1 | 247 | 256 |
| ITU-R BT.1702-3 | 246 | 430 |
| Ofcom | 253 | 461 |
| ISO 9241-391 | 287 | 487 |
| NHK/JBA | 265 | 495 |
| all six | 503 | 1,344 |

Look at this again when a text says how a small reversal is read, or when a real video passes that goes
through more than two colours.

martinfrancois accepted this decision on 2026-12-28. On 2026-12-27 martinfrancois had
decided that [issue 1014](https://github.com/martinfrancois/seizurecheck/issues/1014) moves to the Research
milestone.
