# Decision review

## Does this change make a lasting decision?

Yes. The analysis model says what a red transition is and leaves three points to the code: what
is kept per pixel for the red test, which fields a red flash rule holds, and how a result says
what the red rule rests on. Each was a choice between options that the code alone does not show.

## Decision records of this change

- Added docs/adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md: the
  analysis keeps code values and the saturated-red flag, computes chromaticity only for pixels
  whose flag changed, and skips work on frames without transitions, with the measured memory and
  speed.
- Added docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md: a red flash
  rule holds its clause, its chromaticity distance and the note on it, and takes every other
  limit from the luminance rule.
- Added docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md: an evidence note on the red
  rule says that 0.2 rests on thin evidence, and the reading of black is listed when a red
  transition against black was found.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md: no point of this change needed the
  procedure, because the three choices are about the code and the result, not about what a
  standard means.
- docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md: ITU-R, Ofcom and NHK/JBA use
  the ISO definition of a red flash, and reports say that 0.2 rests on thin evidence.
- docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md: "more than 0.2" and "0.2 or more" stay
  two comparisons.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: the analysis versions go up
  with the results, next to the pinned digests.
- docs/adr/0038-agent-choices-under-the-owners-autonomy-rule.md: the rule the three records of
  this change were decided under.
- docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md and
  docs/adr/0064-the-frame-before-is-always-inside-the-lookback.md: the lookback that red
  transitions share.
- docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md,
  docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md and
  docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md: runs, the counting
  window, the flash area and the merge of fast flashes, which red transitions share.
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md: the red share on
  linear light in the content's primaries, counting apart from luminance, and black.
- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integers in every
  comparison that decides a verdict.
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: rule sets as data and shared stages.
- docs/adr/0056-repeat-subsampled-chroma-samples.md and
  docs/adr/0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md: the R'G'B' code
  values the red test reads from Y'CbCr video.
- docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md and
  docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md: the run rings and
  the failures that red flashes reuse.
