---
status: accepted
date: 2026-12-20
decision-makers: [martinfrancois]
consulted: ["martinfrancois, through his PEAT 1.6 measurement on [issue 444](https://github.com/martinfrancois/seizurecheck/issues/444) of 2026-12-06"]
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Extended flashing counts red runs, and small areas over the count limit

## Context and Problem Statement

[ADR 0035](0035-extended-flashing-is-a-warning.md) turns flashing that lasts more than five seconds
into a warning under ITU-R BT.1702-3 (Annex 1, Guideline 1), Ofcom (Annex 1, paragraph 2) and
ISO 9241-391:2016 (5.2.4). [ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)
measured it: a frame was near the limit when its pixels with four or more luminance runs in the
last second covered more than the rule set's area limit, and the warning came when such frames
filled 80% of a five-second span. That left two gaps.

- [Issue 556](https://github.com/martinfrancois/seizurecheck/issues/556): only luminance runs
  counted. Five seconds of red flashing near the limit between the red primary and grey 127,
  which are as bright as each other, drew no warning. The same changes between black and white
  did. The texts speak of flashing in general, and a red flash is one of the flashes they limit.
- [Issue 444](https://github.com/martinfrancois/seizurecheck/issues/444): flashing over the count
  limit on less than a quarter of the frame passes on its area. It never drew the warning however
  long it lasted, because its pixels never covered the area limit.

The texts give no number for either. How does seizurecheck decide that a frame is near the limit?

## Decision Drivers

* A warning never changes a verdict (ADR 0035), so the choice moves no pass or fail.
* Step 1 of the [four-step procedure](0015-four-step-procedure-for-interpretations.md) asks for a
  published source first.
* The measure reuses the run counts the verdict already keeps, per kind of flash, so it costs no
  second analysis.
* The counting stages of luminance and of red transitions deliver their frames in their own
  order, so state that mixes both kinds in one frame would have to wait for the slower stage.
* [Issue 448](https://github.com/martinfrancois/seizurecheck/issues/448) (a pass does not say how
  close the video came to the area limit) and
  [issue 555](https://github.com/martinfrancois/seizurecheck/issues/555) (a flash under a quarter
  of the screen that still covers a large part of the view) are to be settled in one record. This
  record leaves to it whether an area should follow the viewing condition.

## Considered Options

* Each kind near the limit on its own, and over the count limit on more than 1.5% of the frame
* Each kind near the limit on its own, and over the count limit on any area
* Each kind near the limit on its own, and over the count limit at an end of the measured range
* Luminance and red runs counted together on each pixel

## Decision Outcome

Chosen option: "Each kind near the limit on its own, and over the count limit on more than 1.5% of
the frame", because it follows the verdict, which counts each kind of flash on its own, and its
share reproduces the two PEAT observations below.

A frame is near the limit for luminance flashes, and apart from them for red flashes, when one of
these holds:

* its pixels with four or more runs of that kind in the last second cover more than the rule
  set's area limit, as ADR 0051 decided;
* its pixels over the count limit for that kind, more than six runs in the last second, cover
  more than 1.5% of the frame.

The span, the 80% and the timing stay as ADR 0051 and
[ADR 0149](0149-extended-flashing-is-timed-on-whole-frames.md) set them. Each kind is timed on its
own. The warnings of the two kinds whose frames overlap or touch are one warning, as the warnings
of two joined states are. The area a warning reports is the largest count of pixels with four or
more runs among its frames. The state of the second red test of
[ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md) has
the red warning of its own test, and its warnings join the first state's.

The sources for the share, in the order of step 1:

* 1a, another standard: none gives a number for extended flashing.
* 1b, the Trace Center's test videos: none expects an extended-flashing warning.
* 1c, a tool maker. [HardingFPA, questions 4 and 5](https://www.hardingfpa.com/technical-support/how-to-interpret-hardingfpa-results/)
  describes a warning for flashing above 3 Hz with a change of at least 20 cd/m2 over less than
  25% of the screen. It gives no minimum area for an extended warning.
* Cambridge Research Systems, *Guidelines on Flashing Images and Regular Patterns in Television*,
  explanatory notes, 2004, pp. 1, 4 and 5. Section 3.1.1 (i) uses a connected region of one square
  degree when counting the area of a flash. On the assumed 4:3 display that is 1/75 of the screen.
  That fraction depends on the viewing geometry. The notes discuss extended flashing separately
  and give no such threshold for the combined area of a 16:9 picture.
* [PEAT 1.6 measurements](https://github.com/martinfrancois/seizurecheck/issues/444).
  On 2026-12-06 martinfrancois tested centred boxes at 960 by 540 and 30 frames per second.
  Each box showed white for three frames and black for three, for ten seconds. PEAT warned from
  0:04.90 to the end for 136 by 76 pixels (1.99% of the picture) and gave no warning for 96 by
  56 pixels (1.04%).

On 2026-12-20 martinfrancois chose 1.5%, three pixels in 200, as a provisional threshold for
the warning. It lies near the middle of the two measured shares. Those examples tell us how PEAT
treated two boxes at one size and rate. They leave open which quantity PEAT measures and where
it draws the line. Step 2 cannot distinguish the candidate shares because the reference verdicts
stay the same. At 5 Hz for ten seconds, flashing over 5% of the frame draws a warning for either
kind of flash. The standard's area limit still governs the verdict.

The gradual red readings of
[ADR 0280](0280-count-synchronized-single-channel-red-excursions.md) do not feed the warning. They
give a count per synchronized area at the flash limit only, not the run count of each pixel that
the four runs need.

### Consequences

* Good, because 5 s of red flashing near the limit now draws the warning that the same pattern in
  luminance draws.
* Good, because long flashing over the count limit on a small area, which Harding FPA and PEAT
  both flag, draws the warning, while a box of 1.04% of the frame, which PEAT passes without one,
  draws none.
* Good, because no verdict changes, so the analysis versions and the result digests of the Trace
  videos stay as they were.
* Bad, because the measurements leave the exact cutoff uncertain. A published threshold for
  this warning could change which small flashing areas draw it.
* Bad, because the share is of the frame. On a large screen viewed from close, 1.5% of the frame
  covers more of the view than on the screen the texts assume. The record for issues 448 and 555
  decides whether an area should follow the viewing condition, and it can change this share with
  it.
* Bad, because the batched paths of the analysis measure the area near the limit on more frames,
  and the red counting stages of the three rule sets keep one more limit in their rings.

### Confirmation

`crates/seizurecheck-core/tests/flash/extended.rs` holds the tests. The timed tests run on
luminance and on red flashes at every frame rate. `the_share_over_the_count_limit_holds_at_25_frames_per_second_on_every_kind_of_content`
sits on both sides of the 1.5%, `flashing_on_a_small_area_counts_only_over_the_count_limit_at_any_frame_rate`
on both sides of the count limit, and `luminance_and_red_flashing_near_the_limit_at_once_draw_one_warning`
checks that the two kinds make one warning.
`the_two_boxes_measured_with_peat_bracket_the_warning_at_five_flashes_a_second` checks the
two measured boxes. `five_flashes_a_second_on_five_percent_of_the_frame_warn_for_either_kind`
checks the 5% case. The share is the constant
`EXTENDED_FLASHING_OVER_THE_COUNT_LIMIT` in `crates/seizurecheck-core/src/rule_set.rs`, which cites
this record.

## Pros and Cons of the Options

### Each kind near the limit on its own, and over the count limit on more than 1.5% of the frame

Each kind of flash has its own frames near the limit. A frame is near the limit when its pixels
with four or more runs are over the area limit, or its pixels over the count limit are over 1.5%
of the frame.

* Good, because each kind is counted on its own, as the verdict counts it
  ([ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)).
* Good, because 1.5% lies inside the range the PEAT measurement gives.
* Bad, because two measurements leave the choice of the midpoint open to judgment.

### Each kind near the limit on its own, and over the count limit on any area

As the chosen option, but any pixel over the count limit puts the frame near the limit.

* Good, because it needs no number of seizurecheck's own, and step 2 would take it as the
  strictest value.
* Bad, because a single flickering pixel for five seconds would draw the warning.
* Bad, because PEAT gives a box of 1.04% of the frame no warning.

### Each kind near the limit on its own, and over the count limit at an end of the measured range

As the chosen option, with the share just above 1.04% or at 1.99% of the frame.

* Good, because each end is one of the two measured boxes.
* Bad, because each end rests on one measurement of one box at one size and timing, and a share at
  an end decides the case next to it by chance.

### Luminance and red runs counted together on each pixel

A pixel's luminance runs and red runs add up, and the sum is held against the four runs and the
count limit.

* Good, because a frame with both kinds of flashing near the limit at once is near it even where
  neither kind alone is.
* Bad, because the verdict never adds the two kinds, so the warning would count flashes the
  verdict does not.
* Bad, because the two counting stages deliver their frames in their own order, and a sum needs
  both before it can judge a frame.

## More Information

The studies in [section 6 of flash measurement details](../research/flash-measurement-details.md#6-extended-flashing)
measured the time to a response to red or coloured flicker. They give no area threshold for
this warning. [The analysis model](../architecture/analysis-model.md#extended-flashing)
describes the calculation. Revisit the share when the viewing condition is settled or when a
source gives a threshold for the warning. [The ISO ballot checklist, W4](https://github.com/martinfrancois/seizurecheck/issues/821)
asks how changing the size and resolution of the picture should affect the result.
