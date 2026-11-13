# Decision review

## Does this change make a lasting decision?

Yes. The analysis model leaves three points of these stages open, and each was settled by choosing
between options that the code alone does not show: what the lookback holds at low frame rates, how
the per-pixel state is stored, and what one failure is.

## Decision records of this change

- Added docs/adr/0064-the-frame-before-is-always-inside-the-lookback.md: the frame before is
  compared also when it is more than 66 ms old, so that a video below 15.15 frames per second has
  transitions.
- Added docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md: a clock turns
  intervals into frame numbers, a run is a 32-bit value, and each ring place is one plane, with
  the measured memory and speed.
- Added docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md: one failure
  per stretch of frames over the area limit, and which numbers it holds.

## Records in force that this change relies on

- docs/adr/0008-standards-text-decides-over-harding.md and
  docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md: every boundary follows the wording of
  its own text.
- docs/adr/0015-four-step-procedure-for-interpretations.md: how the point the analysis model left
  open was decided.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: each rule set has its own
  analysis version, pinned next to the digest of its results.
- docs/adr/0036-analyse-the-whole-frame.md: no border is trimmed before the area is measured.
- docs/adr/0038-agent-choices-under-the-owners-autonomy-rule.md: the rule the three records of
  this change were decided under.
- docs/adr/0041-render-trace-definitions-in-rust-and-check-them-against-traces-generator.md: the
  frames of Trace's definitions that the tests analyse.
- docs/adr/0042-photometric-model-per-standard-and-content-type.md: which display each rule set
  assumes.
- docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md: the transition
  rule.
- docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md: runs, the half-open second,
  and pacing as a consequence of the count.
- docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md: the flash area.
- docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md: the merge interval of
  ISO 9241-391.
- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integers in every
  comparison that decides a verdict.
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: rule sets as data, shared stages, and
  the shape of the `Analyzer`.
