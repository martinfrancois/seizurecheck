---
status: accepted
date: 2026-12-17
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Vivid red inside the flash area refuses the NHK/JBA relaxed tier

## Context and Problem Statement

Rule 1 (3) of the NHK/JBA guideline (revision of 1 April 2020) opens with
「前項(1)の条件を満たした上で」 ("having met the condition of item (1)"), where item (1) states that
flashing of "vivid red" must be treated with particular care.

[ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) kept the
relaxed tier away from the red flash rule itself, but did not check whether the luminance flash
area entering the relaxed tier contained vivid red transitions. As a result, gentle flashing over
more than 25% of the frame that mixed vivid red with luminance changes below 40 cd/m2, where the
vivid red portion did not by itself exceed the separate rule 1 (1) red-flash area or count limit,
passed through the relaxed tier with only a warning.

## Decision Drivers

* Honour the opening condition of rule 1 (3) so gentle flashing that includes vivid red inside the
  flash area cannot pass through the relaxed tier.
* Do not let vivid red pixels outside the luminance flash area disturb or reset an ongoing
  relaxed-tier span such as the two-second duration limit.
* Keep streaming and all-six batched analysis paths identical and avoid adding overhead on frames
  below the 25% flash area limit.
* Keep lenient-reading evaluation accurate under [ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md)
  and bump `NHK_JBA_2020.analysis_version` per [ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md).

## Considered Options

* Deny the relaxed tier on any frame with a red transition anywhere in the frame and close the open tier use
* Deny the relaxed tier on a frame where a pixel in the luminance flash area also has a vivid red transition in the counting window
* Leave the relaxed tier unchanged and rely solely on rule 1 (1)

## Decision Outcome

Chosen option: "Deny the relaxed tier on a frame where a pixel in the luminance flash area also has a vivid red transition in the counting window", because it enforces rule 1 (3)'s precondition directly on the flashing pixels without letting unrelated red pixels elsewhere in the frame reset relaxed-duration, relaxed-rate or relaxed-strength tracking.

When the luminance flash area exceeds 25% and at least one pixel in that flash area also has a
vivid red transition within the current one-second window (in either the content's own primaries
or BT.709 primaries per [ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md)),
`TierState` records a luminance `Limit::Flashes` failure citing `rule 1 (3)` and marks the open
tier use as having broken a limit so no relaxed-tier warning is emitted, while leaving the open
tier use intact. Because this changes NHK/JBA outcomes on clips where vivid red appears inside a
gentle luminance flash area, `NHK_JBA_2020.analysis_version` is raised from 1 to 2 per
[ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md).

### Consequences

* Good, because gentle flashing that includes vivid red inside the flash area fails rule 1 (3) even
  when the vivid red subset stays at or below 25% of the frame or below four red flashes.
* Good, because a vivid red pixel outside the luminance flash area leaves ongoing relaxed-tier
  duration, strength and rate tracking untouched.
* Good, because the per-pixel overlap scan runs only when the luminance flash area already exceeds
  25% and short-circuits at band and block granularity, adding zero cost on clean frames.
* Neutral, because clips whose vivid-red pixels already fail rule 1 (1) now report both the rule
  1 (1) red failure and the rule 1 (3) luminance failure instead of a red failure plus a relaxed-tier
  warning.

### Confirmation

Confirmed by `crates/seizurecheck-core/tests/flash/nhk_jba/red_in_relaxed_tier.rs` (covering
`red20grey30`, `dim20grey30`, `red26grey30`, one red pixel inside vs. outside the flash area,
in-window vs. expired red transitions, `a_red_pixel_elsewhere_keeps_the_relaxed_duration_failure`,
and streaming vs. `batch_all6` parity), by `crates/seizurecheck-core/tests/flash/result_digest.rs`
against `trace-reference-results.tsv`, and by `crates/seizurecheck-cli/src/mapping.rs`.

## Pros and Cons of the Options

### Deny the relaxed tier on any frame with a red transition anywhere in the frame and close the open tier use

Refuse the relaxed tier whenever any red detection in the frame reports a transition on the current
frame, treating the frame as below the tier area limit and closing the open tier use.

* Good, because implementation is trivial.
* Bad, because a single unrelated red pixel outside the flash area closes the open tier use and
  resets the two-second duration clock, turning a real `RelaxedDuration` failure into a pass.

### Deny the relaxed tier on a frame where a pixel in the luminance flash area also has a vivid red transition in the counting window

Check exact per-pixel overlap between pixels in the luminance flash area and pixels with a vivid
red transition within the current one-second window, recording a luminance flash-limit failure
under rule 1 (3) without closing or resetting the open tier use.

* Good, because it checks exact per-pixel overlap over the one-second window across both streaming
  and `batch_all6` paths.
* Good, because unrelated red pixels elsewhere in the frame cannot reset an ongoing tier use.
* Bad, because it adds a small window-overlap helper across the bit-sliced and packed counter layouts.

### Leave the relaxed tier unchanged and rely solely on rule 1 (1)

Keep the relaxed tier independent of vivid red and catch vivid red only when red flashes alone
exceed rule 1 (1).

* Good, because no code or analysis version changes.
* Bad, because clips like `red20grey30` that mix vivid red into a gentle luminance flash area
  continue to pass through the relaxed tier with only a warning.
