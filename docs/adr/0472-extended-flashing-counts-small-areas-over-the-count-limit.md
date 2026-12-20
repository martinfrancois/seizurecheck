---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois]
consulted: ["martinfrancois, through his PEAT 1.6 measurement on [issue 444](https://github.com/martinfrancois/seizurecheck/issues/444) of 2026-12-06"]
informed: [Future maintainers and coding agents working on this repository]
---

# Extended flashing counts small areas over the count limit

## Context and Problem Statement

[ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md) puts a
frame near the limit when its pixels with four or more runs in the last second cover more than the
rule set's area limit. Flashing over the count limit on less than a quarter of the frame passes on
its area, and it never drew the extended-flashing warning however long it lasted
([issue 444](https://github.com/martinfrancois/seizurecheck/issues/444)). Harding FPA and PEAT both
warn on that case. ITU-R BT.1702-3, Ofcom and ISO 9241-391 give no number. From which area on does
such flashing put a frame near the limit?

## Decision Drivers

* A warning never changes a verdict ([ADR 0035](0035-extended-flashing-is-a-warning.md)), so the
  choice moves no pass or fail.
* Step 1 of the [four-step procedure](0015-four-step-procedure-for-interpretations.md) asks for a
  published source first.
* A single flickering pixel must not draw the warning.
* [Issue 448](https://github.com/martinfrancois/seizurecheck/issues/448) (a pass does not say how
  close the video came to the area limit) and
  [issue 555](https://github.com/martinfrancois/seizurecheck/issues/555) (a flash under a quarter
  of the screen that still covers a large part of the view) are to be settled in one record. This
  record leaves to it whether an area should follow the viewing condition.

## Considered Options

* Over the count limit on more than 1.5% of the frame
* Over the count limit on more than 1/75 of the frame
* Over the count limit on any area
* Over the count limit at an end of the measured range

## Decision Outcome

Chosen option: "Over the count limit on more than 1.5% of the frame", because it reproduces the two
PEAT observations below and martinfrancois chose it on 2026-12-20 as a provisional threshold.

A frame is near the limit for a kind of flash, luminance or red
([ADR 0448](0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md)), when one of
these holds:

* its pixels with four or more runs of that kind in the last second cover more than the rule
  set's area limit, as ADR 0051 decided;
* its pixels over the count limit for that kind, more than six runs in the last second, cover
  more than 1.5% of the frame.

The span, the 80%, the timing and the area a warning reports stay as they are. The report gives that
area against the area limit, so a warning for the second case has an area within the limit, which
narrows [ADR 0147](0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md).

The sources for the share, in the order of step 1:

* 1a, another standard: none gives a number for extended flashing.
* 1b, the Trace Center's test videos: none expects an extended-flashing warning.
* 1c, a tool maker. [HardingFPA, questions 4 and 5](https://www.hardingfpa.com/technical-support/how-to-interpret-hardingfpa-results/)
  describes a warning for flashing above 3 Hz with a change of at least 20 cd/m2 over less than
  25% of the screen. It gives no minimum area for an extended warning.
* Cambridge Research Systems, *Guidelines on Flashing Images and Regular Patterns in Television*,
  explanatory notes, 2004. Its extended test starts at a third of the flashing that fails, and it
  does not say a third of what. A third of the area limit, 8.3% of the frame, would miss the box of
  1.99% that PEAT warned on. Section 3.1.1 (i) counts only regions of one square degree or more
  toward the area of a flash. On the assumed 4:3 display that is 1/75 of the screen, 1.33%.
* [PEAT 1.6 measurements](https://github.com/martinfrancois/seizurecheck/issues/444).
  On 2026-12-06 martinfrancois tested centred boxes at 960 by 540 and 30 frames per second.
  Each box showed white for three frames and black for three, for ten seconds. PEAT warned from
  0:04.90 to the end for 136 by 76 pixels (1.99% of the picture) and gave no warning for 96 by
  56 pixels (1.04%).

1.5%, three pixels in 200, lies near the middle of the two measured shares. Those examples tell us
how PEAT treated two boxes at one size and rate. They leave open which quantity PEAT measures and
where it draws the line. Step 2 cannot distinguish the candidate shares because the reference
verdicts stay the same. The standard's area limit still governs the verdict.

### Consequences

* Good, because long flashing over the count limit on a small area, which Harding FPA and PEAT
  both flag, draws the warning, while a box of 1.04% of the frame, which PEAT passes without one,
  draws none.
* Good, because no verdict changes, so the analysis versions stay as they were.
* Bad, because the measurements leave the exact cutoff uncertain. A published threshold for
  this warning could change which small flashing areas draw it.
* Bad, because the share is of the combined area. Many scattered pixels that flicker for seconds,
  such as strong noise, can add up to it, where Harding FPA asks for connected regions.
* Bad, because the share is of the frame. On a large screen viewed from close, 1.5% of the frame
  covers more of the view than on the screen the texts assume. The record for issues 448 and 555
  can change this share.
* Bad, because a small flash that moves draws no warning. The runs are counted on each pixel, and an
  object that moves on leaves each pixel after a few. The count of
  [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md) follows a moving flash only
  over the area limit, and the warning of
  [ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md) starts at a quarter
  of the frame for these rule sets. [What a pass does not cover](../what-a-pass-does-not-cover.md)
  says so.
* Bad, because the batched paths of the analysis measure the area near the limit on more frames.

### Confirmation

In `crates/seizurecheck-core/tests/flash/extended.rs`,
`the_share_over_the_count_limit_holds_at_25_frames_per_second_on_every_kind_of_content`
sits on both sides of the 1.5% and `flashing_on_a_small_area_counts_only_over_the_count_limit_at_any_frame_rate`
on both sides of the count limit.
`the_two_boxes_measured_with_peat_bracket_the_warning_at_five_flashes_a_second` checks the
two measured boxes, `five_flashes_a_second_on_five_percent_of_the_frame_warn_for_either_kind`
the 5% case, and `a_small_flash_that_moves_draws_the_warning_only_where_each_pixel_sees_its_flashes`
the limit for a moving flash. The share is the constant `EXTENDED_FLASHING_OVER_THE_COUNT_LIMIT` in
`crates/seizurecheck-core/src/rule_set.rs`, which cites this record.

## Pros and Cons of the Options

### Over the count limit on more than 1.5% of the frame

A frame is near the limit when its pixels over the count limit are over 1.5% of the frame.

* Good, because 1.5% lies inside the range the PEAT measurement gives.
* Bad, because two measurements leave the choice of the midpoint open to judgment.

### Over the count limit on more than 1/75 of the frame

The share is one square degree on the 4:3 screen of the explanatory notes.

* Good, because the number is published, by the company whose engine PEAT uses, and lies inside the
  measured range too.
* Bad, because the notes use it for the smallest region that counts at all. They don't connect it
  with the extended test.
* Bad, because one square degree is another share of a 16:9 picture.

### Over the count limit on any area

Any pixel over the count limit puts the frame near the limit.

* Good, because it needs no number of seizurecheck's own, and step 2 would take it as the
  strictest value.
* Bad, because a single flickering pixel for five seconds would draw the warning.
* Bad, because PEAT gives a box of 1.04% of the frame no warning.

### Over the count limit at an end of the measured range

The share is just above 1.04% or at 1.99% of the frame.

* Good, because each end is one of the two measured boxes.
* Bad, because each end rests on one measurement of one box at one size and timing, and a share at
  an end decides the case next to it by chance.

## More Information

Revisit the share when the viewing condition is settled or when a source gives a threshold for the
warning. [The ISO ballot checklist, W4](https://github.com/martinfrancois/seizurecheck/issues/821)
asks how changing the size and resolution of the picture should affect the result.
