---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, for issue 556, whose scope martinfrancois agreed"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Extended flashing times red flashes apart from luminance flashes

Narrowed by [ADR 0601](0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md): over the area
limit, most red flashes that move fail now, also where they are as bright as their surroundings. One that
jumps half its width or more between two changes, or turns slowly to or from red, still draws neither a failure nor a
warning.

## Context and Problem Statement

[ADR 0035](0035-extended-flashing-is-a-warning.md) turns flashing that lasts more than five seconds
into a warning under ITU-R BT.1702-3 (Annex 1, Guideline 1), Ofcom (Annex 1, paragraph 2) and
ISO 9241-391:2016 (5.2.4). [ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)
measured it from luminance runs alone. Five seconds of red flashing near the limit between the red
primary and grey 127, which are as bright as each other, drew no warning, while the same changes
between black and white did ([issue 556](https://github.com/martinfrancois/seizurecheck/issues/556)).
The texts speak of flashing in general, and a red flash is one of the flashes they limit. How do
red flashes count toward the warning?

## Decision Drivers

* A warning never changes a verdict (ADR 0035), so the choice moves no pass or fail.
* Step 1 of the [four-step procedure](0015-four-step-procedure-for-interpretations.md) asks for a
  published source first.
* The measure reuses the run counts the verdict already keeps, so it costs no second analysis.
* The counting stages of luminance and of red transitions deliver their frames in their own
  order, so state that mixes both kinds in one frame would have to wait for the slower stage.

## Considered Options

* Each kind of flash near the limit on its own
* Luminance and red runs counted together on each pixel
* Luminance flashes alone

## Decision Outcome

Chosen option: "Each kind of flash near the limit on its own", because the verdict counts each kind
on its own, and the maker of Harding FPA publishes the same rule for its extended test (step 1c).

A frame is near the limit for luminance flashes, and apart from them for red flashes, when its
pixels with four or more runs of that kind in the last second cover more than the rule set's area
limit. The four runs, the span and the 80% stay as ADR 0051 set them, and the timing as
[ADR 0149](0149-extended-flashing-is-timed-on-whole-frames.md) did. Each kind is timed on its own.
The warnings of the two kinds whose frames overlap or touch are one warning, as the warnings of two
joined states are. The area a warning reports is the largest count of pixels with four or more
runs among its frames. The state of the second red test of
[ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md) has
the red warning of its own test, and its warnings join the first state's.

The sources:

* Cambridge Research Systems, *Guidelines on Flashing Images and Regular Patterns in Television*,
  explanatory notes, 2004, in the part on the cumulative risk of successive sequences, defines
  extended flashing by red or luminance flashing.
* The HardingFPA HD user's manual 3.6.0, p. 86, counts the warning levels of the luminance or of
  the red analysis toward its extended failure. Neither text adds the two up.
* Red responses build up over the time the warning looks at. Red flicker of 15 c/s brought a
  response after 0.4 to 4.2 s, on average 1.4 to 1.6 s
  ([Takahashi and Tsukahara 1976](https://doi.org/10.1016/0013-4694(76)90040-7), Tables I to III).

The gradual red readings of
[ADR 0280](0280-count-synchronized-single-channel-red-excursions.md) do not feed the warning. They
give a count per synchronized area at the flash limit only, not the run count of each pixel that
the four runs need.

### Consequences

* Good, because 5 s of red flashing near the limit now draws the warning that the same pattern in
  luminance draws.
* Good, because no verdict changes, so the analysis versions and the result digests of the Trace
  videos stay as they were.
* Bad, because flashing that is near the limit only when both kinds are added up draws no warning.
* Bad, because a flash that moves is not seen here. The runs are counted on each pixel, and an
  object that moves on leaves each pixel after a few. Over the area limit such a luminance flash
  fails by [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md) or draws the
  warning of [ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md). A red
  one that is as bright as its surroundings draws neither.
* Bad, because the red counting stages of the three rule sets keep one more limit in their rings.

### Confirmation

The timed tests of `crates/seizurecheck-core/tests/flash/extended.rs` run on luminance and on red
flashes at every frame rate. `luminance_and_red_flashing_near_the_limit_at_once_draw_one_warning`
checks that the two kinds make one warning, and `three_red_flashes_a_second_on_thirty_percent_draw_a_warning`
holds the case of issue 556.

## Pros and Cons of the Options

### Each kind of flash near the limit on its own

Each kind of flash has its own frames near the limit and its own five-second spans.

* Good, because each kind is counted on its own, as the verdict counts it
  ([ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)).
* Bad, because each rule state keeps two timings.

### Luminance and red runs counted together on each pixel

A pixel's luminance runs and red runs add up, and the sum is held against the four runs.

* Good, because a frame with both kinds of flashing at once is near the limit even where neither
  kind alone is.
* Bad, because the verdict never adds the two kinds, so the warning would count flashes the
  verdict does not. A change between black and red would count twice.
* Bad, because the two counting stages deliver their frames in their own order, and a sum needs
  both before it can judge a frame.

### Luminance flashes alone

The warning stays as ADR 0051 built it.

* Good, because it needs no change.
* Bad, because long red flashing passes without a word, although every text with the warning limits
  red flashes too.

## More Information

The studies in [section 6 of flash measurement details](../research/flash-measurement-details.md#6-extended-flashing)
measured the time to a response to red or coloured flicker. [The analysis model](../architecture/analysis-model.md#extended-flashing)
describes the calculation.
