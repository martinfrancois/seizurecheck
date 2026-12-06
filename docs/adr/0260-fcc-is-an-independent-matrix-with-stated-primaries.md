---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: [martinfrancois]
informed: [martinfrancois]
---

# FCC is an independent matrix with stated primaries

## Context and Problem Statement

[Issue 15](https://github.com/martinfrancois/seizurecheck/issues/15) includes files refused for
matrix code 4, FCC. ITU-T H.273 V4, July 2024, section 8.3, Table 4 and equations 45 to 47
fully define this conversion. Its luma weights are 0.30, 0.59 and 0.11. BT.601 uses
0.299, 0.587 and 0.114. The matrix alone does not state primaries or a transfer function.
The core does not describe the historical NTSC primary set associated with FCC.
How should FCC enter the existing colour description without substituting another system?

## Decision Drivers

* The matrix and the primaries determine different stages of conversion and photometry.
* Existing readable files must keep their colour descriptions and results.
* A missing primary set must not become an unsupported historical set by guesswork.

## Considered Options

* Add FCC and require supported stated primaries
* Substitute BT.601
* Keep refusing every FCC file

## Decision Outcome

Chosen option: "Add FCC and require supported stated primaries", because H.273 supplies
complete matrix and range definitions while supported stated primaries already have their
own photometry. `Matrix::Fcc` uses the existing integer conversion with its exact rational
weights. Section 8.3, equations 30 to 38 define both range scalings; the existing same-depth,
same-range rounding and clipping policy of ADR 0058 applies.

The decoder keeps each supported stated primary set, transfer function and range independent.
FCC weights apply only to conversion from Y'CbCr. Photometry uses the stated primaries' weights.
Missing transfer and range retain the existing Y'CbCr defaults, SDR video and narrow range.
FCC with absent primaries is refused with an error naming that absence. This narrows the
missing-primary inference in [ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md).
It also narrows the FCC refusal retained by [ADR 0249](0249-map-smpte432-to-p3-d65.md).
No primary set or transfer function is added, and all other unsupported tags remain refused.

No analysis version changes: previously readable files keep their conversion and photometry;
FCC files previously received no verdict. Issue 15 remains open for its other descriptions.

### Consequences

* Good, because a file with FCC and supported stated primaries reaches the matching photometry.
* Good, because no FCC file is silently converted with BT.601 weights.
* Bad, because an FCC file without primaries remains unreadable until a separate decision
  supplies a justified interpretation.

### Confirmation

`fcc_keeps_its_stated_colour_and_photometry` checks generated files through `VideoFile`, RGB
conversion and literal luminance. `fcc_preserves_every_source_sample` checks decoded planes.
`fcc_without_primaries_is_refused` checks the separate absent-primary fixture.
The core conversion tests cover both ranges, depths, endpoints and independent chroma signs.
The pre-existing digest rows and public refusal tests retain the other colour decisions.

## Pros and Cons of the Options

### Add FCC and require supported stated primaries

Implement only code 4's defined matrix. Refuse its absent primaries rather than invent a
primary set; take every supported stated colour property independently.

* Good, because the supported subset has complete source definitions.
* Bad, because some FCC files still need a primary-set decision.

### Substitute BT.601

Treat code 4 as the BT.601 matrix and reuse its primary inference.

* Bad, because different luma weights produce different RGB code values and luminance.
* Bad, because a matrix tag does not establish BT.601 primaries.

### Keep refusing every FCC file

Retain the existing refusal even when all colour properties are supported and stated.

* Good, because the set of readable files stays unchanged.
* Bad, because a fully defined conversion remains unavailable.

## More Information

[ITU-T H.273 V4, July 2024](https://www.itu.int/rec/T-REC-H.273-202407-I), section 8.3,
Table 4 and equations 30 to 38 and 45 to 47 are the primary source. The repository contains
only generated media and paraphrased requirements, not the standards document.
