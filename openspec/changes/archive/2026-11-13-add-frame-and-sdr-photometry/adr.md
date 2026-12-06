# Decision review

## Does this change make a lasting decision?

Yes. The analysis model leaves four points of these stages open, and each was settled by choosing
between options that the code alone does not show. The model left the chroma filter to the change
that adds colour conversion, which is this one.

## Decision records of this change

- Added docs/adr/0056-repeat-subsampled-chroma-samples.md: every pixel takes the chroma sample
  that covers it, and nothing is interpolated.
- Added docs/adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md:
  luminance uses the four-decimal weights of the standards, chromaticity the matrix WCAG prints,
  and a pixel without light is not a saturated red.
- Added docs/adr/0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md: the integer
  conversion keeps the file's bit depth and range, with coefficients of 30 fractional bits derived
  from Kr and Kb.
- Added docs/adr/0059-frames-own-their-samples-as-16-bit-values-and-are-checked-once.md: a frame
  owns 16-bit samples and refuses invalid input when it is built.

## Records in force that this change relies on

- docs/adr/0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md: the analysis
  lives in `seizurecheck-core`, which never depends on FFmpeg.
- docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md: a saturated red has a red
  share of at least 0.8 on linear values, under every rule set.
- docs/adr/0023-rust-for-the-core.md: decoded values stay integers, transfer functions are lookup
  tables, and floating-point functions come from `libm`.
- docs/adr/0038-agent-choices-under-the-owners-autonomy-rule.md: the rule the four records of this
  change were decided under.
- docs/adr/0042-photometric-model-per-standard-and-content-type.md: the three SDR models, white at
  200 cd/m2, and the signal level of narrow and full range.
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md: the red share in
  the content's own primaries, and black without a chromaticity.
- docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: units of 1/65,536,
  tables built with `libm` and pinned by SHA3-256 digests, integers after the tables.
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: what a frame holds.
