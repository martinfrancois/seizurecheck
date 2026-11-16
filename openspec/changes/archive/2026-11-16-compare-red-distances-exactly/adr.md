# Decision review

## Does this change make a lasting decision?

Yes, one. A chromaticity distance is compared on the exact fractions of the integer tristimulus
values, in 256 bits with the standard library, and the rounded u' and v' serve for reading only.

## Decision records of this change

- Added docs/adr/0210-red-distances-are-compared-on-the-exact-fractions.md: the exact comparison,
  the options of a crate, of a margin under 0.2 and of keeping the rounding, the distances of the
  test pairs, and which way the luminance rounding of ADR 0053 errs.
- Narrowed docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: the
  chromaticity is no longer compared rounded.
- Narrowed docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md: the
  distance's comparison and its 16-bit terms.

## Records in force that this change relies on

- docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md
- docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md
- docs/adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md
- docs/adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md
