## Context

The frame validator and conversion already derive plane sizes and sample indices from per-axis
shifts. Only the enum and FFmpeg layout admission restrict them to three layouts.

## Goals / Non-Goals

Read the three requested layouts with exact samples and odd-sized planes. Do not add codecs,
containers, resampling, chroma siting or deinterlacing.

## Decisions

Add `Cs411`, `Cs410` and `Cs440` with shifts `(2, 0)`, `(2, 2)` and `(0, 1)`.
Reuse rounded-up dimensions and shifted indices. The decoder continues to read through
FFmpeg's descriptions, with vertical chroma rows separate from luma. ADR 0246 documents the
extension to the existing interpretation and its limits. Packed `uyyvyy411` keeps its refusal
because its non-uniform luma steps cannot be expressed by the generic reader.

## Risks / Trade-offs

Nearest-sample repetition extends to four-pixel blocks. It does not model a player's chroma
interpolation or field-dependent chroma siting. Existing accepted frames keep their exact
conversion and photometry, so rule-set analysis versions do not change.

## Migration Plan

Keep original fixture bytes, including their historical `unsupported-` names. Replace their
refusal expectations with independent sample assertions and new decoded digests. Add literal
5-by-5 fixtures, run the full generator, and check all existing byte/digest differences.

## Open Questions

None.
