---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# BT.2020 constant luminance keeps its reconstruction curve

## Context and Problem Statement

[Issue 15](https://github.com/martinfrancois/seizurecheck/issues/15) includes BT.2020
constant-luminance input. H.273 matrix code 10 needs a nonlinear reconstruction before display
photometry. The existing SDR-video transfer group contains several distinct curves, and
quantization takes some valid nominal colours outside the nominal reconstruction domain.
Which curve, excursion policy and deterministic arithmetic should this matrix select?

The [research note](../research/bt2020-constant-luminance.md) gives the official source clauses,
pinned reference implementation, independent rounding certificates and analytic error bound.

## Decision Drivers

* Preserve the reconstruction curve before exact transfer tags become a display group.
* Preserve independent colour properties and existing carrier and layout support.
* Accept quantized nominal colours and retain SDR headroom through green recovery.
* Use deterministic per-sample arithmetic with independently verified table entries.
* Preserve every existing matrix's conversion and display-photometry results.

## Considered Options

* Carry the smooth curve in a distinct matrix variant and preserve positive excursions
* Alias constant luminance to the non-constant-luminance matrix
* Require every reconstructed component to remain in the nominal domain
* Clamp intermediate components to nominal black and white
* Extend the linear toe below zero
* Restrict acceptance to 10/12-bit narrow-range 4:4:4 FFV1
* Infer the reconstruction curve from the SDR-video display group

## Decision Outcome

Chosen option: "Carry the smooth curve in a distinct matrix variant and preserve positive excursions",
because the exact-tag check retains the needed reconstruction information, the excursion policy
accepts quantized nominal colours, and independently certified tables support a deterministic inverse.

`Matrix::Bt2020Constant` means matrix 10 with the exact smooth H.273 curve shared by transfer
codes 1, 6, 14 and 15. The decoder MUST validate an explicit effective tag from that set before
grouping it as `Transfer::SdrVideo`. Missing transfer and every other curve MUST be refused for
this matrix. Core frames using this variant MUST have `Transfer::SdrVideo`; the matrix variant
carries the curve contract even though the public conversion interface has no transfer argument.

Supported stated primaries remain independent. Missing primaries retain the BT.2020 fallback,
marked unstated. Both ranges, all equal component depths from 8 through 16, and every otherwise
supported planar carrier and chroma layout remain available. Existing metadata-consistency,
layout and chroma-repetition rules continue to apply. Matrix 10 does not force BT.2020 primaries,
a particular container, or a depth chosen from the transfer tag's name. Packed RGB retains its
identity-matrix treatment. Missing range retains the existing narrow-range default.

Restore nonlinear red and blue with the sign-dependent chroma factors before recovering green
in the linear reconstruction domain. The exact constants satisfy `alpha = 1 + 5.5 beta` and
`4.5 = 0.45 alpha beta^-0.55`, using the small root. Negative curve inputs MUST be floored at
zero. Positive inputs above one MUST retain the power branch; they MUST NOT be clipped to
nominal white before contributing to green. This continuation is a project interpretation,
not a complete integer-decoder policy prescribed by H.273.

Normalize Y/C to signed Q40 and round the four undoubled factors to Q40. Restore red and blue
at Q40. Use 65,537-entry forward and inverse tables sampled uniformly on [0,2], with step
1/32768, correctly rounded Q28 values and integer interpolation. Recover green at Q28 with
weights 10000, 2627 and 593 and divisor 6780, floor it, then shift exactly to Q40 for the
forward lookup. Retain floored restored red and blue directly, since the continuous forward
and inverse curves cancel there. Signed intermediate division rounds nearest with ties toward
positive infinity; wide products use i128. Final RGB retains the input depth and range and
clips only to the stored-code limits after rounding.

The converter builds the tables once with `libm`; full SHA3-256 checks pin every u32
little-endian entry to the independently certified mathematical values. The research generator
uses 60/80-digit convergence and exact rational rounding-bin checks for all entries and factors.
No per-sample floating-point operation is needed. The all-input domain proof bounds every
positive lookup input below two for every supported depth and range.

The analytic pre-final-round error is below 0.004168 stored code at 16-bit full range and below
0.003566 at 16-bit narrow range, with smaller bounds at lower depths. This bound assumes the
pinned table entries and the specified integer operations without overflow. It permits a
one-code final integer difference at a rounding boundary; it does not promise exact agreement
with the continuous reference for every input. It does not bound source Y/C quantization error.

Reconstruction produces RGB codes for the existing SDR photometric models. Its linear green
is not display luminance, and its fixed reconstruction weights do not replace the stated
primaries' photometric weights. Existing transfer tables and results remain unchanged. Analysis
versions stay unchanged because these inputs previously received no verdict; changing an existing
accepted input's verdict would violate this scope.

This narrows [ADR 0058](0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md)
with a nonlinear inverse, and the constant-luminance exclusions and missing-transfer default of
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) and
[ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md).
The HDR clipping and metadata decisions of ADR 0090 remain unchanged. Other reconstruction
curves, chromaticity-derived matrix 13 and ICtCp remain under issue 15.

### Consequences

* Good, because decoded constant-luminance samples keep their stated reconstruction and primaries.
* Good, because nominal quantized colours and positive headroom reach the existing photometry.
* Bad, because conversion adds two tables and nonlinear integer lookups.
* Bad, because a sub-code approximation still has final rounding differences near half codes.
* Neutral, because the four lossless acceptance fixtures establish their own sample preservation,
  not universal codec or carrier conformance.

### Confirmation

Run the optional [numerical generator](../research/bt2020-constant-luminance/generate.py) with
an external empty output directory, as the research note describes. Its complete table pins are
`a286272e7a591ef143b2a3e87f4aa72eea1d4912b4d4234f41701014e502e303` for f and
`a821c6b86fdfb2c402942061e74fc81a83af690e25c1ab3662626c9a374b3da9` for h.
Compare its 450 literal vector rows to `crates/seizurecheck-core/tests/data/bt2020-constant-vectors.csv`.

`bt2020_constant_curve_tables_match_independent_smooth_functions` in
`crates/seizurecheck-core/tests/photometry_tables.rs` checks production hashes.
`bt2020_constant_matches_independent_vectors_across_depths_and_ranges`,
`bt2020_constant_preserves_quantization_excursions` and the other constant-luminance checks in
`crates/seizurecheck-core/tests/conversion.rs` cover conversion, frame contracts and row layouts.
`crates/seizurecheck-decode/tests/decode/constant_luminance.rs` checks decoded planes and literal
RGB for aliases 1/14 at 10-bit narrow range and 6/15 at 12-bit full range, plus transfer refusals.
Each acceptance fixture has three pictures at 25 Hz. Verify all pictures, not just its metadata.

Run `cargo test --locked -p seizurecheck-core --test conversion`,
`cargo test --locked -p seizurecheck-core --test photometry_tables` and the decoder/command
constant-luminance tests. Preserve previous fixture digests and existing conversion results.
Run `cargo xtask check-adr`, validate the active OpenSpec change while present, then archive it
before the complete `ci/run`. Focused checks do not substitute for full integration or platform CI.

## Pros and Cons of the Options

### Carry the smooth curve in a distinct matrix variant and preserve positive excursions

Use exact-tag validation, a curve-specific matrix variant, negative flooring and an above-one
power extension with independently pinned integer tables.

* Good, because reconstruction information survives SDR display grouping.
* Good, because the arithmetic has an all-input domain enclosure and a stated error bound.
* Bad, because a new nonlinear inverse needs separate tables and verification.

### Alias constant luminance to the non-constant-luminance matrix

Reuse the existing weighted conversion and its BT.2020 coefficients.

* Bad, because CL recovers green in a linear domain and uses sign-dependent chroma factors.
* Bad, because equal fixed weights do not make the two coding transforms equivalent.

### Require every reconstructed component to remain in the nominal domain

Refuse when restored red/blue or recovered linear green leaves [0,1].

* Good, because no out-of-domain continuation is needed.
* Bad, because forward quantization alone triggers refusal for 806 of 4,913 nominal colours
  in the 10-bit narrow grid and 841 in the 12-bit grid described in the research note.

### Clamp intermediate components to nominal black and white

Clamp restored red and blue before the inverse transfer, and green before the forward transfer.

* Bad, because 10-bit narrow input `[489,804,372]` changes green from code 493 to 494 when its
  above-one blue is clipped before reconstruction.
* Bad, because the nominal upper clamp discards SDR headroom that the display model retains.

### Extend the linear toe below zero

Continue f with slope 4.5 and h with slope 1/4.5 for negative inputs.

* Good, because it continues the toe without a derivative change at zero.
* Bad, because negative reconstructed components contribute negative light to green; input
  `[151,800,460]` then yields green 65 instead of 64 at 10-bit narrow range.
* Bad, because the pinned zimg Rec.709 reference floors those inputs and the existing
  photometric models treat below-black light as black.

### Restrict acceptance to 10/12-bit narrow-range 4:4:4 FFV1

Accept only a convenient lossless fixture subset of carriers, ranges, layouts and depths.

* Good, because the first sample-preservation fixtures need few combinations.
* Bad, because the H.273 scaling, all-input arithmetic proof and existing decoder contracts
  support the wider adopted scope without such a restriction.

### Infer the reconstruction curve from the SDR-video display group

Accept every transfer currently mapped to `Transfer::SdrVideo`, including an absent tag's default.

* Bad, because gamma 2.2, gamma 2.8 and SMPTE 240M do not select the adopted smooth curve.
* Bad, because a display grouping cannot reconstruct information lost before matrix inversion.

## More Information

The research note cites H.273 V4 sections 8.1 to 8.3, BT.2020-2 Tables 3 to 5, BT.2100-3
Tables 6 and 7, Matroska and FFV1 clauses, and zimg commit
`67e0603271c080e22c8429856dd4a8a56587e61e`. The zimg evidence supports the negative-floor,
above-one behavior; it supplies neither a normative requirement nor a bit-identical float oracle.
The research generator imports no production code and stores its outputs outside the repository.
