---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# YCgCo uses its equal-depth integer inverse

## Context and Problem Statement

[Issue 15](https://github.com/martinfrancois/seizurecheck/issues/15) includes refused YCgCo files.
ITU-T H.273 V4, July 2024, section 8.3, Table 4 distinguishes equal-depth YCgCo from reversible
forms with different component depths. The core stores one depth for all components. How should
it support the defined equal-depth form without guessing the other colour properties?

## Decision Drivers

* Conversion must match the stated matrix and preserve source samples.
* The matrix does not identify primaries or a transfer function.
* Previously readable files must retain their results.

## Considered Options

* Add equal-depth YCgCo with stated primaries
* Substitute an existing YCbCr matrix
* Keep refusing YCgCo

## Decision Outcome

Chosen option: "Add equal-depth YCgCo with stated primaries", because H.273 supplies its exact
integer inverse in section 8.3, equations 54 to 57. Apply that inverse, then clip each RGB component
to the code limits. Equations 27 to 29 and 33 to 35 establish the range handling: the inverse
operates directly on code values in both ranges. Do not apply the 219/224 chroma scaling used by
narrow-range YCbCr matrices. Signed i64 intermediates cover every supported 8-to-16-bit input.

The decoder requires supported stated primaries and retains transfer and range independently.
Missing transfer and range keep the existing planar defaults. Missing primaries receive no
verdict: YCgCo supplies no primary set to infer. This narrows
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) and the matrix refusal in
[ADR 0249](0249-map-smpte432-to-p3-d65.md). RGB storage continues to identify the identity matrix.
The frame model's rejection of unequal component depths remains in force; reversible YCgCo-R,
YCgCo-Re and YCgCo-Ro are not added by this decision.

No analysis version changes. Accepted colour descriptions retain their arithmetic and results;
YCgCo files previously received no verdict. Reference expectations and digest pins stay unchanged.
The old `ffv1-unsupported-matrix.mkv` keeps its bytes and becomes an acceptance fixture. A separate
ICtCp fixture preserves unsupported-matrix coverage. Issue 15 remains open for other tags.

### Consequences

* Good, because a fully described equal-depth YCgCo file reaches its stated photometry.
* Good, because no primary set or transfer function is substituted.
* Bad, because files without primaries and reversible layouts remain unsupported.

### Confirmation

The public decoder tests named `ycgco_` verify metadata, literal RGB and luminance, every source
sample and absent-primary refusal. Core `ycgco_` conversion tests cover all supported depths,
both ranges, independent chroma signs, clipping boundaries and subsampled rows. The command
checks its matrix report and no-verdict behavior. Existing reference digests and the smoke digest
must retain their pins.

## Pros and Cons of the Options

### Add equal-depth YCgCo with stated primaries

Implement matrix code 8's inverse for the equal-depth frames the core represents. Require an
explicit primary set instead of deriving one from the matrix.

* Good, because the supported case has a defined inverse and independently supported photometry.
* Bad, because this does not cover the reversible unequal-depth formats.

### Substitute an existing YCbCr matrix

Interpret YCgCo samples with BT.601 or BT.709 conversion.

* Bad, because its component relationships and range handling are different.

### Keep refusing YCgCo

Leave every file with this matrix without a verdict.

* Good, because no new conversion needs maintenance.
* Bad, because equal-depth files with complete supported metadata remain unnecessarily refused.

## More Information

[ITU-T H.273 V4, July 2024](https://www.itu.int/rec/T-REC-H.273-202407-I), section 8.3,
Table 4 and equations 23 to 38 and 51 to 65 define the distinction. Only generated fixtures and
paraphrased requirements belong in the repository; no standards document is included.
