---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Read additional chroma layouts with sample repetition

## Context and Problem Statement

[Issue 14](https://github.com/martinfrancois/seizurecheck/issues/14) requests 4:1:1, 4:1:0 and 4:4:0
video. The core frame represents only 4:4:4, 4:2:2 and 4:2:0, so the decoder refuses the other
three layouts. This excludes the 4:1:1 chroma used by 525-line DV, even when the existing
FFmpeg build decodes the file.

Frame validation, conversion and the decoder's sample reader already use horizontal and
vertical subsampling shifts. Their integer arithmetic rounds plane dimensions up and repeats
samples over the block each chroma position covers. How should the additional layouts enter
this contract?

## Decision Drivers

* Read stored sample values without resampling them.
* Cover partial chroma blocks at odd widths and heights.
* Preserve conversion and photometry for every previously accepted frame.
* Keep codec and container support outside this change.

## Considered Options

* Extend the existing frame layouts and sample-repetition rule
* Convert the new layouts to full-resolution chroma in FFmpeg
* Keep refusing the layouts until chroma siting is modelled

## Decision Outcome

Chosen option: "Extend the existing frame layouts and sample-repetition rule", because the
existing size and indexing arithmetic already expresses these layouts without a new filter.

| Layout | Horizontal shift | Vertical shift | Pixels sharing one chroma sample |
| --- | --- | --- | --- |
| 4:1:1 | 2 | 0 | Four by one |
| 4:1:0 | 2 | 2 | Four by four |
| 4:4:0 | 0 | 1 | One by two |

The frame adds `Cs411`, `Cs410` and `Cs440`. Each chroma dimension is the frame dimension
divided by the corresponding block size, rounded up. A pixel takes the chroma sample at its
column and row divided by those block sizes, rounded down. A 5 by 5 frame therefore needs
10, 4 or 15 samples in each chroma plane, respectively. Samples outside the bit depth and
incorrect plane lengths remain errors.

The decoder maps FFmpeg's descriptor shifts to the new variants and keeps the existing
component readers, byte-order handling and bounds checks. Vertically subsampled chroma
still requires rows separate from the luma plane. No codec, container or scaler is added.

Packed `uyyvyy411` remains refused. Its six-byte groups store luma at offsets 1, 2, 4 and 5,
while [FFmpeg 9.0.2's descriptor](https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/libavutil/pixdesc.c)
states a constant step of four. The generic reader cannot follow that layout. Its descriptor points at wrong sample positions; the literal NUT fixture is refused because
its rows are too short for those positions. Explicit refusal also covers padded rows. A literal
4-by-2 NUT fixture pins the refusal. Supporting this non-uniform packing needs a separate
sample reader and is outside the three planar formats requested here.

This extends ADR 0056's repetition interpretation without changing its arithmetic for the
old layouts. Chroma siting and field order still do not alter sample selection. Repetition
over four-pixel blocks does not reproduce interpolation by a display, and its colour edges
have a wider block than 4:2:0 or 4:2:2. This change makes no claim to reconstruct those edges
or field-specific chroma. Rule-set analysis versions stay unchanged because the old accepted
frames retain the same samples, conversion and measurements.

### Consequences

* Good, because all three layouts reach photometry with their original sample values.
* Good, because existing shift-based validation and conversion cover partial edge blocks.
* Bad, because colours near chroma edges still differ from an interpolating display.
* Neutral, because admitting a pixel layout does not add a codec or container to the decoder.

### Confirmation

`crates/seizurecheck-core/tests/chroma.rs` checks literal 5-by-5 pixel maps, luminance and saturated
red for each layout and field order. It accepts exact plane lengths and rejects lengths one
sample shorter and longer at 8, 10 and 16 bits.

`crates/seizurecheck-decode/tests/decode/chroma.rs` checks the original three fixtures against
literal chroma samples extracted from their raw packets independently of seizurecheck. Their
historical `unsupported-` names remain, preserving the original files byte for byte. Three
new 5-by-5 raw NUT fixtures have literal planes written by `generate.sh`; their tests check
every stored sample and explicit pixel coordinates across block edges. Raw NUT leaves the
matrix unstated, so these tests also pin the existing small-picture BT.601 fallback.

Run the focused core frame, conversion, photometry and table tests and the decoder suite.
Run the entire fixture generator, compare every original file's bytes, and check that only
the three former refusals and the new fixtures gain decoded digests.

## Pros and Cons of the Options

### Extend the existing frame layouts and sample-repetition rule

Represent the layouts directly and derive their plane sizes and sample positions from shifts.

* Good, because the core and decoder preserve the encoded samples without a second conversion.
* Bad, because this keeps the limitations of chroma repetition at colour edges.

### Convert the new layouts to full-resolution chroma in FFmpeg

Use FFmpeg's scaler to hand the core only layouts it already accepts.

* Good, because the core frame type would need no new variants.
* Bad, because resampling changes the samples and introduces filter and build dependencies.

### Keep refusing the layouts until chroma siting is modelled

Continue returning no verdict for these files while designing a field-aware interpolation rule.

* Good, because it would avoid extending the repetition interpretation.
* Bad, because it ties basic layout support to a separate change that can alter existing verdicts.
