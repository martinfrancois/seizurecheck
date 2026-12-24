---
status: accepted
date: 2026-12-20
decision-makers: [martinfrancois, implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Report the luminance at each end of a red transition

Narrowed by [ADR 0601](0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md): a red flash that
moves has a failure of its own now, and that failure gives the luminances of its transition too.

## Context and Problem Statement

[Issue 426](https://github.com/martinfrancois/seizurecheck/issues/426) gives
a 10-bit BT.709 signal that alternates a very dark red with black or dark grey.
On the BT.1886 model the red has a luminance of 36/65,536 cd/m². The grey has
1/65,536 cd/m². Four rule sets fail both sequences for red flashes. Ofcom and ISO
pass because their display model gives light even at black and the red share
stays below the limit. Should a minimum level exclude either change?

## Decision Drivers

* [ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)
  leaves a minimum luminance open.
* What a standard's text says comes before a study or a tool's practice.
* The two endpoints can differ greatly in luminance. A dim red can alternate with white.
* A failure can cover many colours. The report must identify a pair the analysis used.

## Considered Options

* Report the two luminances and keep the red test
* Exclude changes below a minimum level
* Require the smallest change of excess red that the maker of Harding FPA uses
* Raise the black level in the red test

## Decision Outcome

Chosen option: "Report the two luminances and keep the red test", because the texts
decide it (step 1a of the [four-step procedure](0015-four-step-procedure-for-interpretations.md)).
ITU-R BT.1702-3, Annex 1, Guideline 1, and Ofcom Annex 1, paragraph 3, count a change to or from a
saturated red whatever its luminance. ISO 9241-391:2016, 5.2.3, and WCAG 2.2 ask for a share of red
and a change of chromaticity and name no minimum. A minimum would pass what these texts fail. The
studies below give no threshold either, and a reference display's black level alone cannot
establish one. Whoever judges a failure sees from the two figures how dark the
colours are. In [issue 426](https://github.com/martinfrancois/seizurecheck/issues/426)
martinfrancois agreed to keep the verdict and report the figures.

A sampled failure can begin without a new transition in its area. A time range can clip
the start, or the exemption for successive small bursts can end. Under ISO, a patch held
still after 130 changes can return to the plain area when the oldest change leaves the
second. In those cases withhold the pair. Otherwise record the colours only if all sampled candidates
on that frame agree, including candidates outside the failing window. Then the pair
is the same whichever pixel crossed the limit. Keep the saturated red first whichever
way the pixel changed. Measure both colours with that test's photometer. When two red
tests fail together, a measured pair from either one suffices.

### Consequences

* Good, because the reports distinguish a very dark red against black from the same red
  against a brighter colour. No verdict or analysis version changes.
* Bad, because a change between two colours that no screen shows apart from black still fails
  four rule sets. The figures show it, and the reader has to judge it.
* Neutral, because the failure of a flash that moves
  ([ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)) has no pair. That
  count reads luminance alone, so it makes no red flash failure.
* Bad, because the report can give no pair when candidates disagree, even if the
  admitted transitions all share a pair. The analysis keeps no pair for gradual changes.
* Bad, because each sampled detector keeps the frame number and two RGB triples for
  every frame on which the candidates agree. That costs 16 bytes per such frame.

### Confirmation

The tests in `crates/seizurecheck-core/tests/flash/red_video.rs` cover the two
signals and a white endpoint. `result_digest.rs` checks the 792 pinned Trace verdicts
and the existing failure digests. A separate digest checks the red evidence.
The Trace red patterns include RGB (100, 34, 34) in `s011_multi.csv` and
`s021_multi.csv`. Of the 50 distinct triples in the 30 fps CSV files this is
the saturated red with the least red light under full-range BT.1886 with BT.709
primaries and white at 200 cd/m². Its red component is 21.15 on that scale,
its luminance 5.75 cd/m². These are different quantities.

## Pros and Cons of the Options

### Report the two luminances and keep the red test

The JSON and HTML reports give both values in cd/m² or explain why the pair is unknown.

* Good, because the figures use the same display model as the verdict.
* Bad, because they describe the start only.

### Exclude changes below a minimum level

Set a minimum luminance or require the red component to reach 0.05 on the display scale.

* Good, because this would exclude some changes close to black.
* Bad, because ITU-R BT.1702-3 and Ofcom count red changes irrespective of luminance.
* Bad, because the choice of number and even the quantity it applies to lack evidence.

### Require the smallest change of excess red that the maker of Harding FPA uses

Cambridge Research Systems, *Guidelines on Flashing Images and Regular Patterns in Television*,
explanatory notes, 2004, section 3 (ii), counts a red change from 20 on in (R - G - B) x 1.6, with
the components on a scale of 0 to 200. WCAG 2.0 had the same factor and limit on a scale of 0 to 1,
(R - G - B) x 320 over 20, but the two can read different values. The notes speak of a gamma
corrected signal, and WCAG 2.0 of linear values. On a BT.1886 display with white at 200 cd/m², the
BT.709 red primary against black reaches 20 at 2.7 cd/m² if the values are linear, and at
0.05 cd/m² if they are the stored ones.

* Good, because the number is published and, on either reading, would exclude the two signals of
  issue 426 and keep the BT.709 red primary at 4 cd/m², the darkest that provoked a response in the
  studies below. That red reaches 30 on linear values and 120 on stored ones.
* Bad, because the ISO text and the definition in WCAG 2.2 replaced such a test with a change of
  chromaticity, without a minimum ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)).
  Bringing it back would pass changes that those texts fail.
* Bad, because no study of red below 4 cd/m² shows that such changes are harmless.

### Raise the black level in the red test

Measure red on a display that gives some light at black.

* Good, because this represents one class of displays.
* Bad, because that choice can change a verdict for content shown on other displays.

## More Information

[Takahashi and Tsukahara (1976)](https://doi.org/10.1016/0013-4694%2876%2990040-7),
p. 125, give the earlier red flicker test levels as 40, 25 and 4 cd/m². Those
levels do not establish a minimum. [Wilkins, Binnie and Darby (1980)](https://doi.org/10.1016/0301-0082%2880%2990004-0),
p. 92, figure 6, plot mean luminance of striped patterns. The points at 0.1 cd/m²
in the top left panel come from one person and two pattern sizes. They give no
threshold for a red transition. Revisit this question with the
[ISO draft review](https://github.com/martinfrancois/seizurecheck/issues/821).
