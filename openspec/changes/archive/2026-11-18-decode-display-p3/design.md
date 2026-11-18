# Design

## Mapping

Add `SMPTE432` to `stated_primaries`, mapped to the existing `P3D65` variant.
`stated_transfer`, `stated_matrix` and range handling remain independent. A P3 primaries
tag does not imply sRGB transfer or the identity matrix. DCI-P3 has a different white
and remains refused. No unknown tag gains a fallback.

## Regression

Use `VideoFile` on the original generated FFV1 fixture. Assert all colour tags, the
frame's description, its single-frame end, and every source sample. Assert literal
R'G'B' and photometry values for two first-row pixels. Calculate those expectations
outside the Rust implementation using exact BT.709 fractions and 60-digit decimal
BT.1886 arithmetic with the P3-D65 weights of ADR 0090.

Keep the existing name and bytes as evidence of the refusal-to-readable transition.
Only its line in `digests.txt` changes. The generator needs no edit or regeneration.

## Compatibility

The core's colour model and analysis rules already support these primaries. Files
previously accepted retain their results, so their analysis versions stay unchanged.
Further colour tags in issue 15 need separate decisions.
