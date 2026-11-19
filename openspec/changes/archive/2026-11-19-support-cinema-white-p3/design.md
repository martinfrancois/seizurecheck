## Native-white colour

ADR 0278 records the adoption decision.
H.273 V4 section 8.1, Table 2 identifies code 11 with P3 RGB and white x = 0.314, y = 0.351.
Use `Primaries::P3Cinema`, distinct from `Primaries::P3D65`. Derive normalized RGB-to-XYZ
from exact rational primary columns and white scaling, then round half up to units of 1/65536.
The matrix is `29175 18162 11291 / 13729 47290 4516 / 0 3084 59464`.
Luminance weights are `13729, 47291, 4516`; green takes the remainder after red and blue.
Keep the XYZ Y row independently rounded. Do not adapt to D65.

## Acceptance boundary

SDR retains the project's explicit display assumptions. PQ retains native-white absolute
scaling. The primaries code selects neither gamma 2.6, 48 cd/m2, XYZ storage nor full range.
The decoder preserves transfer, matrix and range independently, including HLG tags.
`Analyzer::new` MUST refuse `Primaries::P3Cinema` with `Transfer::Hlg` before detector
allocation pending a justified display model. This is an unsupported rendering interpretation,
not corrupt video. Low-level component mathematics does not establish an analysis contract.
Missing tags retain existing defaults, and unsupported matrix/depth tuples remain refused.

## Evidence and compatibility

The source audit establishes interpretation boundaries, not implementation correctness.
The subsequent independent rational calculation bounds the candidate saturated-red region's
diameter at approximately 0.1762222927, below 0.2. ADR 0278 records its domain and fractions.
The matrix verification receipt matches the nine production integers to that candidate.
This comparison does not verify the complete pipeline or solve all temporal red-flash issues.

The old five primary sets retain their constants. No transfer table or formula changes.
Previously accepted inputs retain their verdicts and original reference expectations. Analysis
versions remain unchanged because newly accepted inputs previously received no verdict.

## Verification

The initial public decoder regression failed with `unsupported primaries smpte431`.
Use the `cinema_white_p3` test filter for core, decoder and CLI checks named in ADR 0278.
Verify independent literal luminance and chromaticity, full/narrow range, SDR/PQ, exact white,
tag independence, source-sample preservation and HLG refusal with no verdict or fresh report.
Preserve every existing media byte and digest expectation. Add separate new fixture expectations.

Strict OpenSpec validation, ADR validation, focused and full checks, and Standards/Spec review
remain separate completion gates. Archive only after implementation and focused validation,
before full CI. The active change is not archived during documentation preparation.
Issue 15 remains open for colour descriptions outside this scope.
