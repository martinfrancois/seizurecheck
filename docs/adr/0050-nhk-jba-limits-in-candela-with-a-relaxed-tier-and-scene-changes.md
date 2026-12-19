---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Read the NHK/JBA limits in cd/m2, with a relaxed tier and scene changes at 80% of the frame

Narrowed by [ADR 0211](0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md):
PQ and HLG content gets the reading for HDR content only once a pixel goes above 200 cd/m2, and
the numbers for SDR content while every pixel stays at or below it.

Narrowed by [ADR 0338](0338-a-scene-change-continues-the-one-before-only-in-one-direction.md):
a scene change has a direction only when at least 80% of the frame goes that way, in place of
the direction of its larger part with the tie that went to rising, and is an inversion
otherwise, which continues no scene change and which none continues.

Narrowed by [ADR 0407](0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md):
the relaxed tier of rule 1 (3) is also refused on any frame where a pixel in the luminance flash
area has a vivid red transition within the current counting window, failing rule 1 (3) at the
three-flash limit.

## Context and Problem Statement

The NHK/JBA guideline, revised on 1 April 2020, is short. Rule 1 asks to avoid more than 3 flashes
per second, names an area above a quarter of the screen and a luminance change of 10% or more as
the criterion, and allows up to 5 per second when the change stays at 20% or less and the flashing
lasts no more than 2 seconds. Rule 2 limits scene changes with a luminance change above 20% to 3
per second. For HDR content it restates the limits in cd/m2. It does not say what the percentages
refer to, how the relaxed tier turns into a verdict, or how much of the screen a scene change
involves. No test media exist for it. How does seizurecheck check it?

## Decision Drivers

* The guideline's own text decides wherever it states a number.
* martinfrancois decided that red flashes get no relaxed tier
  ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)).
* Harding FPA publishes how its Japan mode treats scene changes.
* Trace has an experimental scene-change set.
* Every limit must be testable on both sides.

## Considered Options

* Percentages as signal level, strict verdict above 3 flashes per second, scene changes by mean luminance
* Percentages of the 200 cd/m2 peak, a relaxed tier with three limits, scene changes as events on 80% of the frame

## Decision Outcome

Chosen option: "Percentages of the 200 cd/m2 peak, a relaxed tier with three limits, scene changes
as events on 80% of the frame", because the guideline's HDR reading itself puts 20 cd/m2 where the
SDR text says 10% and 40 cd/m2 where it says 20%, its note 1 sets the SDR peak to 200 cd/m2, and
the scene-change model is the one a tool maker has published (step 1c).

The guideline never says that its percentages are shares of the peak. That reading is an
interpretation. It rests on the guideline's own numbers, which come before Harding FPA's published
reading of 20% as 20 IRE ([ADR 0008](0008-standards-text-decides-over-harding.md)).

The limits are in the NHK/JBA table of
[Analysis model](../architecture/analysis-model.md#nhkjba-guideline-revision-of-1-april-2020).
Rule 1 fails when a red flash area exceeds a quarter of the frame. It also fails when more than a
quarter of the frame has more than 6 luminance transitions in a second, unless all of these hold:
no more than a quarter has more than 10 transitions in a second, no more than a quarter has such
transitions above 40 cd/m2 (HDR: a quarter of the darker state when that is 160 cd/m2 or above),
and the state lasts no more than 2 s. A pass through this tier is reported as such. Rule 2
counts a scene change when at least 80% of the pixels have a transition above the scene-change
strength in one frame, in either direction, takes the direction of the majority, merges runs of
the same direction and fails above 3 runs in a second. SDR content has no darker-state condition.
HDR content is content with a PQ or HLG transfer function.

### Consequences

* Good, because every number is the guideline's own except the 80% of the frame, which is Harding
  FPA's.
* Good, because the report can say which tier a pass used.
* Bad, because no published test exists. Every row needs a test seizurecheck generates.
* Bad, because a cut where half the picture brightens and half darkens counts as a scene change
  with an arbitrary direction when the halves are equal. The tie goes to rising.
* Bad, because the guideline's phrase "in principle" leaves room that a pass or fail cannot show.

### Confirmation

Trace's `scene_30fps_0p1rl` set, run with this scene-change logic and its own 0.1 threshold, must
agree in all 12 videos. Tests seizurecheck generates must hold each row of the table on both sides of
its limit, the relaxed tier at 10 and 11 transitions, at 40 cd/m2 and one code value above, and at
2 s and one frame more.

## Pros and Cons of the Options

### Percentages as signal level, strict verdict above 3 flashes per second, scene changes by mean luminance

"10%" would be 10 IRE of the video signal, any sequence above 3 flashes per second would fail, and
a scene change would be a jump of the frame's mean luminance.

* Good, because Harding FPA reads the scene-change 20% as 20 IRE.
* Bad, because IRE is a unit of signal level that the guideline never uses, while its HDR reading
  gives the same limits in cd/m2.
* Bad, because a strict verdict ignores rule 1 (3), which martinfrancois's decision on red flashes
  presupposes.
* Bad, because mean luminance misses a cut in which most pixels change and the mean does not.

### Percentages of the 200 cd/m2 peak, a relaxed tier with three limits, scene changes as events on 80% of the frame

The percentages are shares of the nominal peak, the tier is evaluated as written, and a scene
change is a transition that most of the frame makes at once.

* Good, because it follows the text for every number it gives.
* Good, because the event model agrees with 12 of 12 of Trace's scene videos, the per-pixel model
  of rule 1 with 10, and counting without alternation with 9.
* Neutral, because counting scene changes with alternation follows Trace's set and Harding FPA's
  description of a lowered transition limit. Counting every scene change would be stricter, and is
  one flag in the rule set if measurement on the reference set asks for it.

## More Information

The guideline's HDR reading applies to content with regions above 200 cd/m2. An SDR signal peaks
at 200 cd/m2 by note 1, so the transfer function decides. The duration of the relaxed tier is
measured from the first transition inside the first second in which the area condition holds to
the latest transition while it still holds. Harding FPA's manual describes its Japan mode against
the 2006 text, before the HDR reading existed.
