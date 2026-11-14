# Decision review

## Does this change make a lasting decision?

Yes. ADR 0050 decided how the guideline is read, on SDR and on HDR content, and the analysis
model holds its table. Two points were left to the code: how the relaxed tier measures the
strength of a run and the duration of flashing from what the analysis keeps per pixel, and what
a result holds for a limit of the tier, for scene changes and for a pass through the tier. A
third came up when the command reached `main` before this change: what the command does with a
rule set whose results the report can't show. Each was a choice between options that the code
alone does not show.

The guideline's text was read again for this change. The digest in
`docs/standards/nhk-jba-2020.md` and the table of the analysis model state it correctly, so
neither was changed.

## Decision records of this change

- Added docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md: the
  luminance before a run is the earlier sample its first member is measured against, a strong
  run counts while its first member is inside the second, the duration runs between transitions
  read from eleven-place rings, a ring full of runs of the first second dates the flashing from
  the start of that second, with the measured memory and speed.
- Added docs/adr/0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md:
  a failure holds the limit it breaks, each limit of the tier has spans of its own, a failure
  for scene changes is a luminance flash failure of rule 2, a result lists warnings, the order
  of failures that begin at the same frame, and the refusal of a tier or scene changes next to
  a window or an admission rule.
- Added docs/adr/0088-the-command-offers-a-rule-set-once-the-report-can-show-its-results.md: the
  command offers the rule sets without a relaxed tier and without a rule for scene changes, the
  mapping refuses a result the report has no place for, and what must exist before the NHK/JBA
  guideline is offered.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md: the full ring of ADR 0086 went
  through steps 1 and 2. No published source answers it, and no result on the Trace videos
  changes between the two candidates, so the stricter one stands.
- docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md: the guideline uses the ISO
  definition of a red flash, and red flashes get no relaxed tier.
- docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md: "10 percent or more", "20 percent or
  less", "exceeds 20 percent" and "exceeds one quarter" each keep their own comparison.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: the rule set starts at
  analysis version 1 with a pinned digest.
- docs/adr/0036-analyse-the-whole-frame.md: the quarter and the 80% are shares of the whole
  frame.
- docs/adr/0038-agent-choices-under-the-owners-autonomy-rule.md: the rule the two records of this
  change were decided under.
- docs/adr/0042-photometric-model-per-standard-and-content-type.md: sRGB content on a 200 cd/m2
  screen, and SDR video on the BT.1886 display that the guideline's note 1 shares with ITU-R.
- docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md: PQ content at
  its absolute luminance and HLG content on a display of 1,000 cd/m2, the peaks of the
  guideline's note 1.
- docs/adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md: a Michelson contrast
  of exactly 1/17 is no transition, which is the guideline's "more than 1/8 of the dark part".
- docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md,
  docs/adr/0064-the-frame-before-is-always-inside-the-lookback.md and
  docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md: the lookback,
  the earlier sample a transition is measured against, and the frame a transition belongs to.
- docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md,
  docs/adr/0049-flash-area-windows-scale-with-the-frame.md and
  docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md: the windows and
  admission rules that a relaxed tier and scene changes are not combined with.
- docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md and
  docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md: runs, the counting
  window and the flash area, which the tier and the scene changes reuse.
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md: the red share and
  counting red apart from luminance.
- docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md: the limits
  in cd/m2, the verdict of the relaxed tier, scene changes on 80% of the frame, the limits of
  the reading for HDR content, and PQ and HLG content as the content that reading applies to.
- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integers in every
  comparison that decides a verdict.
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: the rule set as data and the shared
  stages.
- docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md and
  docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md: the options of the
  command, which stay as they are for the rule sets it offers, and the rule that a result the
  report has no place for gives no verdict.
- docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md and
  docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md: the run rings,
  here with eleven places, and failures as spans.
- docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md and
  docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md: the red rule of the rule set and
  its evidence note.
