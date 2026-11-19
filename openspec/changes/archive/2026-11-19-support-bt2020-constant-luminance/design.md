# Design

## Context

The existing converter has no transfer argument. Its matrix variant must therefore
identify the supported reconstruction curve. Decoder SDR grouping discards curve
information, so exact-tag validation precedes that grouping.

## Goals / Non-Goals

Support genuine constant-luminance samples without restricting otherwise supported
carriers, layouts, depths or independent primaries. Preserve existing conversion
outputs. This change does not claim support for other reconstruction curves,
chromaticity-derived matrix 13, ICtCp, or every carrier's conformance rules.

## Decisions

Add `Matrix::Bt2020Constant` for the shared smooth curve of transfer codes 1, 6,
14 and 15. Validate those tags at decoding and SDR-video compatibility at frame
construction. Missing transfer is refused because a display group does not specify
the reconstruction curve. Missing primaries retain the BT.2020 fallback.

Normalize to signed Q40; restore red and blue before rounding to stored codes.
Use 65,537-entry Q28 forward/inverse tables over [0,2] and integer interpolation.
Recover green with the exact decimal weights 2627, 6780 and 593. Retain restored
red and blue directly because the two continuous curve directions cancel there.
Use wide intermediates and consistent half-up rounding. Floor negative curve inputs
and continue above white, then clip only final stored codes.

Generate tables once using libm and pin their complete hashes against independent
high-precision arithmetic. The analytic error bound is below 0.004168 stored code
at 16-bit full range. Exact rational certificates establish correctly rounded
entries for the independent table hashes, and production tables match those hashes.
ADR 0279 records the proof and its limits.

## Risks / Trade-offs

A sub-code approximation still changes final rounding at some half-code boundaries.
This requires literal independent tests and a stated precision bound, not an exact
match claim. Quantization alone takes valid nominal RGB outside nominal domains;
strict domain refusal would reject legitimate samples. Upper clipping before green
recovery changes colours. The selected extension needs a recorded interpretation.
