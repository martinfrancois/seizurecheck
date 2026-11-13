# Decision review

## Does this change make a lasting decision?

Yes. The analysis model leaves two points open that decide verdicts: what a caller states as a
viewing condition and how a window follows from it, and at which frames a luminance transition
or a red transition is dated when the synchrony gate and the fine pattern test compare pixels
with each other.

## Decision records of this change

- Added docs/adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md: a
  stated viewing condition is the screen's width and height and the viewing distance in whole
  millimetres, the window is the square with the area of the 10 degree circle of a head-on view,
  and 0.1 degree is a hundredth of that circle's diameter.
- Added docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md: a pixel
  that holds a level or a colour it reached earlier has no transition, so that areas add up
  under the Trace proposal only when they change within 20 ms of each other, at every frame
  rate.

## Records in force that this change relies on

- docs/adr/0010-current-editions-only-one-wcag-choice.md: one rule set for WCAG 2.0, 2.1 and
  2.2.
- docs/adr/0015-four-step-procedure-for-interpretations.md: how the two open points were
  decided.
- docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md: "more than 25%" under WCAG and "25%
  or more" under the Trace proposal, a red distance of "more than 0.2" and of "0.2 or more", and
  the 416 by 416 window for the proposal only.
- docs/adr/0021-viewing-condition-default-with-override.md: the default display and the stated
  screen.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: the analysis versions, pinned
  next to the digests.
- docs/adr/0038-agent-choices-under-the-owners-autonomy-rule.md: the rule the two records of this
  change were decided under.
- docs/adr/0042-photometric-model-per-standard-and-content-type.md: the BT.1886 display for SDR
  video under both rule sets.
- docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md: the transition
  rule that ADR 0071 completes.
- docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md and
  docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md: counting and the flash
  area.
- docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md: the gate.
- docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md: the merge within 15 ms.
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md: the red
  transition, which ADR 0071 completes, and red counted apart with the window of luminance.
- docs/adr/0049-flash-area-windows-scale-with-the-frame.md: the scaled windows, every position on
  an integral image, and the clipped window.
- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integers in every
  comparison that decides a verdict.
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: rule sets as data and shared stages.
- docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md: the fine pattern
  test.
- docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md and
  docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md: the state per
  pixel and what a failure is.
- docs/adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md: the code
  values the red detector compares between two frames.
- docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md: a red flash rule
  takes its other limits from the luminance rule, which now includes the admission rule and the
  window.
- docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md: the note on the red distance and
  the interpretation for red against black, under the two new rule sets too.
