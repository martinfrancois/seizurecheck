---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Cinema-white P3 keeps independent colour tags

## Context and Problem Statement

[Issue 15](https://github.com/martinfrancois/seizurecheck/issues/15) includes refusal of SMPTE431.
H.273 V4, July 2024, section 8.1, Table 2 assigns code 11 P3 RGB chromaticities with white
x = 0.314, y = 0.351. Code 12 uses the same primaries with D65. The
[source audit](../research/dci-p3.md) separates this definition from a cinema projector contract.
Which independently tagged combinations should analysis accept?

## Decision Drivers

* Preserve the stated white and each independently stated colour property.
* Require a justified display model before producing a verdict.
* Preserve constants, tables, formulas and verdicts for the five existing primary sets.
* Separate source interpretation, independent arithmetic and implementation verification.

## Considered Options

* Add native-white P3 for SDR and PQ and defer HLG analysis
* Substitute P3-D65 or adapt cinema white to D65
* Infer the cinema projector contract from SMPTE431
* Accept cinema-white P3 with every existing transfer
* Keep refusing SMPTE431

## Decision Outcome

Chosen option: "Add native-white P3 for SDR and PQ and defer HLG analysis", because the
primary definition and existing SDR interpretations support that scope, PQ defines absolute
light at native white, and the reviewed HLG sources do not justify cinema-white display light.

`Primaries::P3Cinema` describes code 11 separately from `Primaries::P3D65`. Its normalized
RGB-to-XYZ matrix uses R 0.680, 0.320; G 0.265, 0.690; B 0.150, 0.060 and white 0.314, 0.351.
There is no chromatic adaptation. Solve the primary scales against white XYZ
`314/351, 1, 335/351`, then round matrix entries half up in units of 1/65536:

```text
29175 18162 11291
13729 47290  4516
    0  3084 59464
```

The luminance weights are `13729, 47291, 4516`. Green takes the remainder after red and blue,
so white luminance is exact. The XYZ Y row remains independently rounded. This narrows the
D65-only derivation in [ADR 0057](0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md)
only for the new primary set.

SDR retains the explicit project display assumptions of
[ADR 0042](0042-photometric-model-per-standard-and-content-type.md). PQ retains its absolute
scale up to 10,000 cd/m2 at native white, with existing clipping and metadata rules.
SMPTE ST 2084:2014, reaffirmed 2017, section 4.3 supports native-white scaling. These choices
do not assert cinema playback, BT.2100 system conformance or the output of a tone-mapping player.

`Analyzer::new` MUST refuse `Primaries::P3Cinema` with `Transfer::Hlg` before detector
allocation, pending a justified display model. BT.2100-2 and BT.2100-3 Tables 2 and 5 specify
a BT.2020/D65 system and luminance-dependent HLG rendering. Substituting cinema-white P3
weights needs an additional interpretation. Inverting the component curve alone does not
justify it. This refusal does not assert that H.273 universally prohibits the tuple.
The decoder MUST preserve the HLG tag and cinema-white primary description independently.
The command MUST produce no verdict or fresh JSON/HTML report for this combination.

Other supported combinations retain independent matrix, transfer and range handling. The
primaries tag MUST NOT imply 48 cd/m2, gamma 2.6, XYZ storage or full range. Missing properties
retain existing defaults. XYZ primaries, ST 428-1 transfer and unsupported matrix/depth
combinations retain their refusals. This narrows the cinema-white exclusions in
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md),
[ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md) and
[ADR 0249](0249-map-smpte432-to-p3-d65.md).

The five existing primary sets retain their constants and results. No transfer table or
formula changes. Analysis versions stay unchanged because the newly accepted inputs previously
received no verdict. A changed verdict for a previously accepted input would violate this scope.

### Consequences

* Good, because supported SMPTE431 inputs retain native-white measurements.
* Good, because decoding preserves HLG while analysis refuses its unjustified model.
* Bad, because cinema-white P3 with HLG still receives no verdict.
* Neutral, because tag recognition establishes neither carrier conformance nor cinema playback.

### Confirmation

Verify literal primary and white photometry through public APIs, including PQ red luminance
137290000 units of 1/65536 cd/m2 and white 655360000 units. Verify white chromaticity
`12502, 31444`, independent tags, every source sample, narrow/full range, SDR/PQ and the
HLG refusal before allocation with no fresh reports. Preserve original fixture bytes and
reference expectations. Check the five existing primary sets and table digests unchanged.

Run `cargo test --locked --workspace cinema_white_p3` for the core, decoder and CLI checks.
The core checks are `cinema_white_p3_keeps_its_native_white_and_absolute_pq_scale`,
`cinema_white_p3_retains_the_assumed_sdr_display_luminance`,
`analyzer::cinema_white_p3_hlg_has_no_analysis_model` and
`cinema_white_p3_sdr_and_pq_get_a_verdict`. The decoder checks are
`cinema_white_p3_keeps_tags_and_literal_rgb_including_hlg` and
`cinema_white_p3_preserves_every_source_sample` and
`cinema_white_p3_decoded_sdr_and_pq_have_literal_luminance`. The CLI checks are
`cinema_white_p3_sdr_and_pq_report_their_independent_tags` and
`cinema_white_p3_hlg_gets_no_verdict_or_fresh_report`.
Run `cargo xtask check-adr`, `openspec validate support-cinema-white-p3 --strict` while the
change is active, and `ci/run` for integration verification.

## Pros and Cons of the Options

### Add native-white P3 for SDR and PQ and defer HLG analysis

Use a distinct native-white primary matrix with existing SDR and PQ models. Refuse HLG
analysis until its display interpretation is justified.

* Good, because the accepted scope follows the source audit without inventing a white transform.
* Bad, because an HLG file with recognized tags still cannot be analysed.

### Substitute P3-D65 or adapt cinema white to D65

Map code 11 to code 12, or introduce chromatic adaptation before measurement.

* Bad, because substitution changes the stated white and primary luminances.
* Bad, because adaptation needs its own transform and display justification.

### Infer the cinema projector contract from SMPTE431

Treat the primaries tag as selecting 48 cd/m2, gamma 2.6 and XYZ cinema input.

* Bad, because H.273 sections 8.1 to 8.3 assign primaries, transfer and matrix separately.
* Bad, because this overwrites independent tags and assumes unstated viewing conditions.

### Accept cinema-white P3 with every existing transfer

Run existing HLG rendering with cinema-white primary weights as well as SDR and PQ.

* Good, because every recognized transfer reaches analysis.
* Bad, because the component curve does not establish the complete HLG display model.

### Keep refusing SMPTE431

Refuse code 11 even when the other colour properties have supported interpretations.

* Good, because no new rendering assumption is needed.
* Bad, because justified SDR and PQ native-white measurements remain unavailable.

## More Information

The source audit supplies clause references and source limitations, including the unavailable
ARIB STD-B67 version 2.0 text. It does not verify implementation arithmetic or red-region bounds.
The subsequent independent candidate calculation uses exact rational primary columns and
white scaling. Its matrix rows before quantization are:

```text
79169/177840  591427/2134080  24511/142272
4657/22230   256657/355680   24511/355680
0            11159/237120   1936369/2134080
```

For nonnegative linear RGB with `R >= 4 * (G + B)`, the saturated-red cone has rays
`(1,0,0)`, `(4,1,0)` and `(4,0,1)`. With the candidate integer XYZ matrix, the positive
chromaticity denominator makes every interior point a convex combination of those rays'
chromaticities. The region is their triangle, whose diameter is the greatest vertex distance.
The independent calculation gives these squared distances:

* `931473885308293024/29995008482778311025`
* `96930955581633574441/8812801628772973356100`
* `2418576253048480487209/112120126526475570248964`

Each is less than `1/25`; the largest distance is approximately `0.1762222927 < 0.2`.
This extends the red-region argument to this candidate matrix without changing the old five
primary sets. It covers exact chromaticity fractions of nonnegative linear components, not
negative-light transforms or arbitrary future primary sets. The implementation verification
receipt matches all nine candidate integers to
`crates/seizurecheck-core/src/photometry.rs` with SHA-256
`a71958ed4dd4b3800ac58be341c815ce52e9bcce3cbde7f0b4f02a9a9f6ce3d7`.
That comparison verifies the matrix at that source state, not the full photometry pipeline,
regression results or all temporal red-flash behavior.
