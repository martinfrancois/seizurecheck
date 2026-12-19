---
status: accepted
date: 2026-12-17
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Vivid red inside the flash area refuses the NHK/JBA relaxed tier

## Context and Problem Statement

Rule 1 (3) of the NHK/JBA guideline (revision of 1 April 2020) makes the relaxed tier
conditional on rule 1 (1), which calls for particular care with flashing red.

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
* Check the same one-second window for each frame in streaming and batched analysis.
* Count red transitions under either test in [ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md).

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
tier use intact. This narrows the warning rule in
[ADR 0087](0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)
and the effect of the second red test in ADR 0334.

Both sampled and gradual red transitions count. A transition under the BT.709 test alone
rules out the tier on the same terms as one in the content's own primaries.

The change in NHK/JBA outcomes raises `NHK_JBA_2020.analysis_version` from 1 to 2 per
[ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md).

### Consequences

* Good, because gentle flashing that includes vivid red inside the flash area fails rule 1 (3) even
  when the red transitions alone stay within the red count or area limit.
* Good, because a vivid red pixel outside the luminance flash area leaves ongoing relaxed-tier
  duration, strength and rate tracking untouched.
* Neutral, because streaming analysis scans for overlap only when the luminance flash area
  exceeds 25% of the frame. Batched analysis checks a tile while it still holds that frame's
  runs, before the whole frame's area is known. It uses the result only above the same limit.
* Neutral, because a frame that fails the red flash limit under rule 1 (1) also fails the
  luminance flash limit under rule 1 (3) only if the luminance flash area exceeds 25% of the
  frame and a pixel in it has a red transition in the same second.

### Confirmation

Check `crates/seizurecheck-core/tests/flash/nhk_jba/red.rs` for both failures and no warning
on the same flashing pixels. Use `red_in_relaxed_tier.rs` in that directory to check a single
red transition inside and outside the area, its expiry, and the duration of the tier use.
In `crates/seizurecheck-core/src/analysis/batch_all6.rs`,
`a_red_transition_expires_inside_a_batch_of_gentle_flashes` compares streaming analysis with
`ParallelAnalyzer::feed` on planar YCbCr frames. It checks a 20-frame batch with both counter
layouts and a red transition that expires during the batch.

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
* Bad, because each red test stores four bytes per pixel in a band once it detects a
  transition there. A band with transitions under both tests takes eight bytes per pixel.
  Both luminance readings share those dates.

### Leave the relaxed tier unchanged and rely solely on rule 1 (1)

Keep the relaxed tier independent of vivid red and catch vivid red only when red flashes alone
exceed rule 1 (1).

* Good, because no code or analysis version changes.
* Bad, because clips like `red20grey30` that mix vivid red into a gentle luminance flash area
  continue to pass through the relaxed tier with only a warning.
