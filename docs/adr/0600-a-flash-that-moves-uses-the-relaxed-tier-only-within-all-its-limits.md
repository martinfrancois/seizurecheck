---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, for [issue 859](https://github.com/martinfrancois/seizurecheck/issues/859)", "martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A flash that moves uses the relaxed tier only within all its limits

## Context and Problem Statement

Rule 1 of the NHK/JBA guideline allows three flashes a second. Rule 1 (3) allows up to five, and only while
the luminance changes by 20 percent or less, which is 40 cd/m2, and for no more than 2 seconds in a row. Vivid
red rules it out ([ADR 0407](0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md)).

The count of a flash that moves ([ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)) allowed
the ten changes of that tier and asked for none of its conditions. White over 30% of a black frame that changed
eight times in a second failed where it stood still and passed when it moved
([issue 859](https://github.com/martinfrancois/seizurecheck/issues/859)). How does this count apply the tier?

## Decision Drivers

* The guideline names no exception for objects that move. The same flash gets the same limits.
* No strong flash passes because of the tier.
* A gentle, short flash that moves passes with the warning of the tier, as a still one does
  ([ADR 0087](0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)).
* The result is the same frame by frame, in batches, on any number of threads and for a time range.
* Ordinary film takes no noticeably longer.

## Considered Options

* Hold each row of changes against every limit of the tier
* Hold a moving flash to three flashes a second, without the tier
* Count the strong changes in a row of their own

## Decision Outcome

Chosen option: "Hold each row of changes against every limit of the tier", because it applies all of rule 1 (3)
and fails nothing that the guideline allows.

A row of more than six changes within a second now needs the tier. It fails unless all of these hold:

1. **Count.** The row has at most ten changes within a second.
2. **Strength.** No change that leads to the row is too strong. A change is too strong when the pixels that
   change by more than the limit of the tier are over a quarter of the frame by themselves. The strength of a pixel's
   transition is measured from the same origin as in the count per pixel, with the same limit for SDR and for HDR
   content.
3. **Duration.** From the first change of the first rows over the limit to the newest change of a row over it are
   at most 2 seconds, while some row stays over the limit without a break.
4. **No vivid red.** No red transition within the second lies in a cell of a change that leads to the row. One
   pixel is enough, and the transition can be sampled or gradual, under either red test, also where only the
   unbroken reading of the red share has it
   ([ADR 0500](0500-red-transitions-are-counted-a-second-time-without-starting-again.md)).

Strength and red are read where the flash is. That is each piece of touching cells of a change that lies on the change
before or after it in a row, or in a cell beside it. The two are laid over each other as the row links them, and also
along the way that the centre of the change went, because a small lamp on a large object can leave its place while most
of the object still covers its own. A light that comes on once elsewhere in the frame, at the same moment, decides
nothing, as in the count per pixel.

A failure for the strength, the duration or red says more than six changes, which is the limit that then applies.
One for the count says more than ten. Both name rule 1 (3) and the limit of flashes that move.

A use of the tier that breaks none of them draws the warning of the tier. The warning is left out where a warning
for single pixels covers it, and joined with one that overlaps it. A use that breaks a limit removes the warnings
that overlap it, whichever count found them. As for a still flash, a use in a reported frame leaves out the largest
area of all luminance flashes
([ADR 0531](0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md)), because the pixels of a moving flash
would give a smaller area than the warning.

A time range can begin after the frames in which a moving flash broke the tier, while more than six of its changes are
still within the last second. Such a range passes, and neither a failure nor the warning of the tier is about the flash.
The warning of a possible flash on a moving object
([ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md)) stays there, because without it the pass
would show no trace of a flash that fails the whole video. The reason its text gives, that the places overlap too little,
is not exact in this rare case. The text stays as it is, because the case is rare.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1 for the limits,
and step 1 by the text's silence on movement for holding a moving flash to them.

### Consequences

* Good, because the two clips of issue 859 fail alike.
* Good, because a flash that stands still for a while and then moves away uses the tier once. Its 2 seconds run on.
* Bad, because strong pixels of two changes are not added up. A flash whose left half is strong when it brightens and
  whose right half is strong when it darkens stays within the tier, with halves of a quarter of the frame or less.
  The count per pixel adds them.
* Bad, because red counts by cells of 8 by 8 pixels. A red pixel beside a moving flash, in a cell that the flash
  reaches, refuses the tier. That is the strict side.
* Bad, because something elsewhere in the frame that turns strong or red and back in step with two changes of the flash
  in turn is read as a part of it. The count per pixel would ask that it see as many changes. That is the strict side
  too, and leaves no part of a moving object unread.
* Neutral, because the lenient reading of a failure for a flash that moves stays the count of each pixel alone. The
  report names the other readings as not evaluated.
* Neutral, because the strength of a frame is read only when a change over a quarter of it was found.

### Confirmation

`crates/seizurecheck-core/tests/flash/nhk_jba/moving_in_relaxed_tier.rs` holds both sides of six and ten changes, of
40 cd/m2, of a quarter of the frame, of 2 seconds, of the second for red, and of the HDR limits.
`a_moving_flash_uses_the_relaxed_tier_in_batches_as_in_single_frames` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` holds that batches give the same.
`a_red_that_turns_through_four_colours_refuses_a_moving_flash_the_relaxed_tier_in_every_way` in
`crates/seizurecheck-core/tests/agreement.rs` holds it for a red that only the unbroken
reading dates within the second, one frame at a time and in batches.

## Pros and Cons of the Options

### Hold each row of changes against every limit of the tier

The count goes on as before, and a row over six changes is measured against the four conditions.

* Good, because each condition is one the guideline states for flashes above three a second.
* Bad, because the strength and the red changes have to be known by cell, in every path of the analysis.

### Hold a moving flash to three flashes a second, without the tier

The limit becomes six changes, and nothing else changes.

* Good, because it is one number.
* Bad, because a gentle flash that the guideline allows, and that passes where it stands still, fails when it moves.

### Count the strong changes in a row of their own

A second count takes only transitions over 40 cd/m2 and allows six, beside the one that allows ten.

* Good, because the count itself stays as it is.
* Bad, because one strong change among gentle ones does not refuse the tier, as it does in the count per pixel
  ([ADR 0086](0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md)).
* Bad, because the duration and red stay unread.

## More Information

* What would reopen it: a later edition of the guideline that says how objects that move are judged, or footage
  known to be harmless that fails for the strength or the duration of a moving flash alone.

martinfrancois accepted this decision on 2026-12-28.
