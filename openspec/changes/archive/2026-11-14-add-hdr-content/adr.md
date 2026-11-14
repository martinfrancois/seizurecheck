# Decision review

## Does this change make a lasting decision?

Yes. The analysis model fixes the screens for PQ and HLG content but leaves open what code values
above nominal peak show, what HDR metadata does, how the system gamma of HLG is computed in
integers, and which primaries beyond BT.2020 HDR content can have.

## Decision records of this change

- Added docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md: PQ and
  HLG levels above 1 are taken as 1, mastering-display and content-light-level metadata change
  nothing, HLG applies its system gamma through a table of scene luminance, P3 with the D65 white
  has the weights of its matrix, and constant-luminance Y'CbCr and ICtCp are refused by the
  decoder.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md: how the open points were decided.
- docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md: "more than 1/17" under ITU-R and
  "1/17 or more" under WCAG and the Trace proposal.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: the analysis versions go up
  because verdicts on HDR content are new.
- docs/adr/0038-agent-choices-under-the-owners-autonomy-rule.md: the rule ADR 0090 was decided
  under.
- docs/adr/0042-photometric-model-per-standard-and-content-type.md: the PQ and HLG screens under
  every rule set, the SDR limits for Ofcom and ISO on HDR content, and WCAG's HDR wording.
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md: red share and
  chromaticity from the content's own primaries.
- docs/adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md: the ITU-R boundary
  of more than 1/17 for HDR content only.
- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integers after the
  lookup tables.
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: the HDR limits as data and shared stages.
- docs/adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md:
  the printed BT.2020 weights; P3 has none printed.
