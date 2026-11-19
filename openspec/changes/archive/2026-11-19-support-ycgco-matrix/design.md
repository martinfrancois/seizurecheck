## Design

Add Matrix::Ycgco and a conversion variant distinct from identity and weighted YCbCr. Evaluate
the equal-depth inverse in signed integers, then use existing code-limit clipping. All supported
bit depths fit comfortably in i64. No chroma scaling or rounding is needed for this inverse.
Keep current YCbCr arithmetic unchanged. Report the matrix as ycgco.

Require stated supported primaries, following the separation of matrix and primary inference
used for FCC. Leave transfer and range defaults unchanged. Preserve the original YCgCo refusal
fixture as a newly accepted file; use a separate unsupported matrix fixture for refusal coverage.

No analysis version increment is planned: previously supported colour descriptions retain their
results, and YCgCo files previously received no verdict. Verify that claim with the existing
reference and generated digests. Full local checks follow focused public regressions and archive.
