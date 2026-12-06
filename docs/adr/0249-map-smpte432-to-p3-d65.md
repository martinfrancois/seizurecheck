---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# Map SMPTE432 to P3 with the D65 white

Narrowed by [ADR 0260](0260-fcc-is-an-independent-matrix-with-stated-primaries.md): FCC uses its own matrix with supported stated
primaries; absent FCC primaries are refused.

Narrowed by [ADR 0275](0275-ycgco-uses-its-equal-depth-integer-inverse.md): equal-depth YCgCo
is accepted with supported stated primaries; its other colour properties remain independent.

Narrowed by [ADR 0278](0278-cinema-white-p3-keeps-independent-colour-tags.md): SMPTE431 has a distinct cinema-white primary set for SDR/PQ analysis; its HLG combination is refused.

## Context and Problem Statement

[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) explicitly refuses
Display P3 because the core then lacked its description.
[ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md)
subsequently introduced `Primaries::P3D65`, with the chromaticities of SMPTE EG 432-1
and integer luminance weights 15006, 45334 and 5196 over 65536.
The decoder still refuses FFmpeg's `smpte432` tag.
[Issue 15](https://github.com/martinfrancois/seizurecheck/issues/15) asks to connect them.
Does accepting that tag change the other colour properties?

## Decision Drivers

* Primaries, transfer function, matrix and range describe separate properties.
* A matching core description already exists; substituting BT.709 would change luminance.
* DCI-P3 and FCC need their own descriptions and decisions.

## Considered Options

* Map only the primaries tag to P3-D65
* Keep refusing SMPTE432

## Decision Outcome

Chosen option: "Map only the primaries tag to P3-D65", because the core describes exactly
these primaries and the existing mapping reads each other property independently.
A `smpte432` tag alone does not imply sRGB transfer, RGB storage, or full range.
The original fixture states BT.709 transfer and matrix and narrow range; those stay intact.
This narrows ADR 0075 only for SMPTE432. DCI-P3, FCC and every other unimplemented tag
retain their refusal. In particular, FCC's luma weights are not BT.601's.

### Consequences

* Good, because P3-D65 files reach the existing photometry with their stated primaries.
* Good, because previously readable files keep their descriptions and results.
* Neutral, because the fixture keeps its historical `unsupported-primaries` name and bytes
  to demonstrate the transition from refusal to decoding.

### Confirmation

`display_p3_keeps_its_stated_colour_and_photometry` checks the original fixture's metadata,
R'G'B' values and literal luminance values through the public decoder and photometry APIs.
`display_p3_preserves_every_source_sample` compares every sample with the generated source.
The decoder digest test pins the accepted result. Colour mapping tests retain refusals of
SMPTE431 and FCC, and the public refusal tests retain linear and YCgCo refusals.

## Pros and Cons of the Options

### Map only the primaries tag to P3-D65

Use the existing core value for SMPTE432 and let each remaining tag determine its own
property through the existing decoder mapping.

* Good, because the stated primaries have an exact counterpart and no fallback is needed.
* Good, because the P3 primaries work with each transfer function the core already describes.

### Keep refusing SMPTE432

Retain the refusal even though ADR 0090 supplies its core description.

* Good, because the set of accepted files stays unchanged.
* Bad, because files the analysis core can describe still get no verdict.
