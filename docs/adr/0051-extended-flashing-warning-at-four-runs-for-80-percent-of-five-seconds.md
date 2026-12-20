---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The extended-flashing warning needs four runs a second for 80% of five seconds

Narrowed by [ADR 0448](0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md):
red flashes count toward the warning too, timed apart from luminance flashes.

Narrowed by [ADR 0472](0472-extended-flashing-counts-small-areas-over-the-count-limit.md):
flashing over the count limit on more than 1.5% of the frame puts a frame near the limit too.

## Context and Problem Statement

[ADR 0035](0035-extended-flashing-is-a-warning.md) made flashing that lasts more than five seconds
a warning and fixed its outline: activity near the limit in at least 80% of a five-second span. It
left open what "near the limit" is and asked the change that designs the measurement to set it
through the [four-step procedure](0015-four-step-procedure-for-interpretations.md). ITU-R
BT.1702-3 Guideline 1, Ofcom Annex 1 paragraph 2 and ISO 9241-391 5.2.4 give no number. How does
seizurecheck measure activity near the limit?

## Decision Drivers

* The level must be a number in a unit seizurecheck measures: runs of transitions per pixel in the
  last second, and flash area.
* The warning must reuse the counts the verdict already needs, so it costs no second analysis.
* Step 1 of the procedure asks for a published source before a number of our own.

## Considered Options

* Four or more runs in the last second over the rule set's area limit
* One third of the count limit
* Harding FPA's warning levels

## Decision Outcome

Chosen option: "Four or more runs in the last second over the rule set's area limit", because it
is the only published level stated in transitions per second (step 1c), and it reuses the per-pixel
counts and the area test of the verdict.

With `W(f)` the largest `n` such that the pixels with `n` or more runs in the last second exceed
the rule set's area limit at frame `f`, seizurecheck warns when `W >= 4` holds for at least 80% of the
time of any five-second span. Four runs are two flashes a second, two thirds of the limit of six.
The warning exists under ITU-R, Ofcom and ISO, the three rule sets whose texts mention extended
flashing. It never changes a verdict.

No step 2 measurement exists yet. The level is one constant per rule set, and the reference set
decides whether it stays.

### Consequences

* Good, because the warning needs no state beyond the run counts and one ring of per-frame values
  of `W` covering five seconds.
* Good, because a video that fails already shows the failure; the warning adds information only
  for videos that pass.
* Bad, because the level rests on one tool's published configuration and is not confirmed on
  footage.
* Bad, because seizurecheck may warn where Harding FPA does not, or the reverse. Harding FPA's levels
  can't be converted, see below.

### Confirmation

A generated test with two flashes a second over more than a quarter of the frame passes with a
warning when it lasts 6 s and without one when it lasts 4 s. The same test with flashes over
less than a quarter of the frame gives no warning. The constant cites this record.

## Pros and Cons of the Options

### Four or more runs in the last second over the rule set's area limit

The level is a run count of 4, tested with the same area limit as the verdict. EA's IRIS publishes
the same band in its configuration: frames with 4 to 6 transitions in the last second, filling at
least 4 s of a 5 s span.

* Good, because the source states the level in transitions per second.
* Good, because 4 s of 5 s is the 80% that Harding FPA and PEAT also publish.
* Bad, because IRIS counts transitions of the frame's mean luminance, which is not seizurecheck's
  per-pixel count.

### One third of the count limit

The level is a third of what a fail needs. PEAT's user guide words its warning as at least one
third of the level required for an Ofcom failure in at least 80% of the images of any five seconds.

* Good, because PEAT comes from the Trace Center and uses the Harding analysis engine.
* Bad, because the guide does not say what the third is taken of. Taken of the six transitions it
  is two, which is one flash a second. Taken of PEAT's own risk scale it can't be converted to a
  count.

### Harding FPA's warning levels

The level is Harding FPA's: warnings of 0.3 or 0.4 on its risk scale for at least 80% of the most
recent five seconds.

* Good, because Harding FPA is the tool broadcasters know.
* Bad, because Harding publishes no mapping from its risk scale to transitions, luminance or area,
  so the level can't be implemented from published material.

## More Information

Sources with their verification marks are in section 6 of
[flash measurement details](../research/flash-measurement-details.md). The measure is described in
the [analysis model](../architecture/analysis-model.md#extended-flashing).
