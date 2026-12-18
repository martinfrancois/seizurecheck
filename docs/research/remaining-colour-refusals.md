# The colour tags issue 15 still refuses

Audit of the colour handling at `7679ca5ee507de8c21e194d676ef1f1d734fea0d`, 2026-12-13, for
[issue 15](https://github.com/martinfrancois/seizurecheck/issues/15). The accepted tags and
their reasons are in [ADR 0075](../adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)
and the records that narrow it: [ADR 0249](../adr/0249-map-smpte432-to-p3-d65.md),
[ADR 0260](../adr/0260-fcc-is-an-independent-matrix-with-stated-primaries.md),
[ADR 0275](../adr/0275-ycgco-uses-its-equal-depth-integer-inverse.md),
[ADR 0278](../adr/0278-cinema-white-p3-keeps-independent-colour-tags.md) and
[ADR 0279](../adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md).
This note describes what is left, in words of our own, citing the clauses. It restates no
standard text.

The source is ITU-T H.273 V4 (07/2024), whose Tables 2, 3 and 4 list the codes, with
ITU-R BT.2100 for ICtCp and the SMPTE standards named below. A decoder takes each tag as
stated or refuses it by name (ADR 0075). A refused tag gets no verdict, and the message names
the property and the tag.

## Primaries (H.273 V4, 8.1, Table 2)

| Code | Name | What the standard gives | Why there is no verdict |
| --- | --- | --- | --- |
| 4 | `bt470m` | The 1953 NTSC primaries with illuminant C. | The core describes BT.601 525-line (SMPTE 170M) instead, and no photometry constants exist for this set. Code 5, `bt470bg`, is a different set and is accepted as the BT.601 625-line primaries. |
| 8 | `film` | Generic film primaries, colour filters using illuminant C. | The core has no luminance weights or chromaticity matrix for them. |
| 10 | `smpte428` | XYZ, the primaries of a digital cinema distribution master. | XYZ is not R'G'B', and the frame model stores R'G'B' or Y'CbCr. |
| 22 | `ebu3213` | The code 22 primaries FFmpeg names `ebu3213`, with a D65 white; H.273 V4 identifies no corresponding industry specification for the row. | The core has no luminance weights or chromaticity matrix for them. |

SMPTE 431 and 432 are accepted (ADR 0278, ADR 0249). A primaries tag alone does not choose a
transfer, matrix or range; each stays independent.

## Transfer functions (H.273 V4, 8.2, Table 3)

| Code | Name | What the standard gives | Why there is no verdict |
| --- | --- | --- | --- |
| 8 | `linear` | A linear relation in normalized source-linear light. | It defines neither proportional display light nor a display luminance. [The linear-transfer audit](linear-transfer.md) covers this. |
| 9 | `log100` | A logarithmic camera curve, 100:1 density range. | A camera curve needs a scene-to-display interpretation, as linear does. |
| 10 | `log316` | A logarithmic camera curve, 100 times the square root of 10 to 1. | Same as code 9. |
| 11 | `iec61966-2-4` | The xvYCC transfer of extended-gamut Y'CbCr. | It describes a wider code domain than the SDR television display model assumes. |
| 12 | `bt1361e` | The BT.1361 extended colour gamut curve. | It has a different toe and head room from the BT.709 curve the SDR model reads. |
| 17 | `smpte428` | A 2.6 power defined for all values, scaled so a value of 1 ordinarily corresponds to a 48 cd/m2 white, for digital cinema. | It would need its own photometric model at that white, like cinema-white P3 has for SDR and PQ (ADR 0278). |

Transfer codes 1, 4, 5, 6, 7, 13, 14, 15, 16 and 18 (BT.709; gamma 2.2; gamma 2.8;
SMPTE 170M; SMPTE 240M; sRGB; BT.2020 at 10 and 12 bits; PQ; and HLG) are accepted as
[ADR 0075](../adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md),
[ADR 0332](../adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md)
and [ADR 0279](../adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md)
record.

## Matrices (H.273 V4, 8.3, Table 4)

| Code | Name | What the standard gives | Why there is no verdict |
| --- | --- | --- | --- |
| 7 | `smpte240m` | The SMPTE 240M Y'CbCr matrix. | Its coefficients are not the BT.601 ones the core describes for matrix codes 5 and 6, and the core has no matrix variant for it. Accepting transfer and primaries code 7 does not accept this matrix. |
| 11 | `smpte2085` | Y'D'zD'x, the SMPTE ST 2085 colour-difference form for HDR XYZ signals (section 8.3, equations 76 to 78). | It needs an XYZ reconstruction and primaries interpretation of its own. The frame model stores R'G'B' or Y'CbCr, and the decoder refuses XYZ pixel formats by name. |
| 12 | `chroma-derived-nc` | Non-constant-luminance Y'CbCr whose coefficients come from the stated primaries (H.273 section 8.3, equations 39 to 44). | The conversion takes no primaries argument, so it cannot derive them. |
| 13 | `chroma-derived-c` | Constant-luminance Y'CbCr whose coefficients come from the stated primaries (equations 39 to 44, with the constant-luminance equations 66 to 75). | Same as code 12, plus a constant-luminance reconstruction curve of its own. |
| 14 | `ictcp` | ICtCp, the cone-opponent representation of ITU-R BT.2100. H.273 section 8.3 gives separate equation sets for PQ (transfer 16, equations 79 to 81) and HLG (transfer 18, equations 82 to 84). | The core implements neither equation set, and no variant for it exists in the frame model. |
| 15 | `ipt-c2` | IPT-C2, a PQ-based opponent form (section 8.3, equations 85 to 87). | No conversion and no primaries interpretation exist in the core. |
| 16, 17 | `ycgco-re`, `ycgco-ro` | Reversible YCgCo-R at equal luma and chroma depths in the coded signal: two bits above the source RGB depth for code 16 (even), one bit above it for code 17 (odd) (section 8.3, equations 58 to 65). | The core has no matrix variant or conversion for that lifting inverse, whose RGB output sits one or two bits below the coded depth. Only equal-depth matrix 8, with its own inverse at equations 54 to 57, is read (ADR 0275). |

Matrix codes 0 (identity for R'G'B' storage only; on Y'CbCr components the decoder refuses it by
the name `gbr`), 1 (BT.709), 4 (FCC), 5 and 6 (the two BT.601 tags), 8 (YCgCo), 9 (BT.2020
non-constant) and 10 (BT.2020 constant, only with transfer codes 1, 6, 14 or 15, see
Combinations) are accepted.

## Reserved, unspecified and unlisted codes

Unspecified (code 2 in each of Tables 2 to 4) is not a refusal. The decoder fills it in by the
rule of ADR 0075, except where a stated matrix needs more: matrix 10 needs an explicit transfer
code, and FCC and YCgCo need stated primaries. Reserved codes 0 and 3 for primaries and
transfers, and code 3 for matrices, are refused by the name `reserved`. The other reserved
ranges of Tables 2 to 4 (primaries 13 to 21 and 23 to 255, transfers 19 to 255, matrices 18 to
255) have no enumerator in the decoder lists, so the decoder refuses them as that number, like
any other number with no enumerator. Range has no named refusal: narrow (1) and full (2) are
taken as stated, 0 is unspecified, and any other number is refused as that number.

## Combinations

A refused tag stays refused in combination unless a record says otherwise: an accepted partner
tag does not supply the model the refused one needs (ADR 0075). One decoder rule bounds that
sentence. Frames stored as R'G'B', including grey frames that state the identity matrix, take
the identity matrix whatever matrix tag they state, so a refused matrix tag alone does not
refuse R'G'B' storage. A refused primaries or transfer tag still refuses such frames.

Every refusal below happens before photometry in the decoder, except cinema-white P3 with
HLG, which the decoder passes and the analyzer refuses. Either way no rule set gets a verdict.
Each bullet says which model a future change would have to justify before a verdict could be
justified under the rule sets that use that model.

* BT.2020 constant luminance (matrix 10) with a transfer outside codes 1, 6, 14 and 15: the
  decoder refuses it as a constant-luminance transfer, naming the stated transfer or `not
  stated`. This covers a missing transfer and codes 4, 5, 7, 13, 16 and 18, which other
  matrices accept. The decoder fixtures with transfer tags 2, 4, 5, 7, 13, 16 and 18 on this
  matrix are refused, and the ones with tags 1, 6, 14 and 15 are read. Transfers 8, 9, 10, 11,
  12 and 17 are refused on their own anyway, reserved transfers 0 and 3 are refused by the name
  `reserved`, and an unlisted number is refused as that number; with this matrix the decoder
  reports the constant-luminance refusal first in every such case, naming `reserved` or
  `number N`. Only an explicit 1, 6, 14 or 15 selects the shared
  reconstruction curve this matrix needs before its samples reach photometry (ADR 0279).
  With one of those codes, supported stated primaries and both ranges stay independent,
  missing primaries keep the BT.2020 fallback, and the SDR photometric models apply as they
  do for other SDR-video transfers. Grouping a curve for photometry under another matrix
  (codes 4, 5 and 7 as SDR video or gamma 2.2, 13 as sRGB, 16 as PQ, 18 as HLG) does not
  select the reconstruction curve, so no rule set gets a verdict outside the four codes.
* Cinema-white P3 (primaries 11) with HLG (transfer 18): the decoder keeps both tags, and
  `Analyzer::new` refuses the combination before it allocates detectors, whatever rule sets
  were selected, because BT.2100 defines HLG rendering for a BT.2020/D65 system (ADR 0278).
  The same primaries with SDR or PQ transfers are accepted and get a verdict.
* ST 428-1 as a pair (primaries 10 with transfer 17): each tag is refused separately above, for
  XYZ storage and for the missing 48 cd/m2 photometric model, and together they still get no
  verdict. Neither tag makes the other readable in the frame model. A frame in an XYZ pixel
  format is refused by the decoder as CIE XYZ components as well.
* Chromaticity-derived matrices 12 and 13 with any stated primaries: their coefficients come
  from those primaries, which the conversion does not take, and matrix 13 also needs a
  constant-luminance reconstruction curve. Accepting matrix 10 with transfer codes 1, 6, 14 or
  15 does not accept matrix 13, with those transfers or any other.
* ICtCp (matrix 14) with PQ (transfer 16) or HLG (transfer 18), or with any other transfer:
  accepted transfers do not rescue it, because the core has no ICtCp variant of its own and
  H.273 gives separate equation sets for the PQ and HLG cases. The PQ and HLG photometric
  models therefore never receive converted samples from this matrix.
* Linear (transfer 8) and logarithmic (transfers 9 and 10) with otherwise accepted primaries,
  matrix and range, including on R'G'B' storage: still refused by the decoder. No
  scene-to-display interpretation justifies a verdict for them
  ([linear-transfer audit](linear-transfer.md)).
* SMPTE 240M as a system (primaries 7, transfer 7, matrix 7), xvYCC (transfer 11 with matrix
  1 or 5) and BT.1361 extended gamut (transfer 12): primaries 7 and transfer 7 are accepted
  in other combinations, but matrix 7 and transfers 11 and 12 are refused, so these systems
  as stated get no verdict. Accepting one property of a system does not accept the others.
* FCC without stated primaries: refused by the decoder, because FCC establishes no primary
  set (ADR 0260). Accepting it would need a separately justified primary-set interpretation.
  With a supported stated primaries code, FCC is analysed with its transfer and range kept
  independent, as ADR 0260 records.
* YCgCo without stated primaries: refused by the decoder, for the same reason (ADR 0275).
  With a supported stated primaries code, equal-depth YCgCo (matrix 8) is analysed. The
  reversible variants (matrices 16 and 17) stay refused even with stated primaries: section 8.3
  assigns them equations 58 to 65, the lifting form, coded at equal luma and chroma depths two
  (code 16) or one (code 17) bits above the source RGB depth, and the core has no variant or
  conversion for that inverse. Matrix 8 at unequal component depths uses the same equations in
  H.273 and likewise stays outside the equal-depth acceptance above.

## Evidence in the tree

The decoder unit test `the_tags_that_remain_refused_are_refused_by_name` in `colour.rs` pins
each refused name in the tables above, the reserved names, and the constant-luminance
transfers outside codes 1, 6, 14 and 15. The decoder fixtures pin the same constant-luminance
boundary on files, and the cinema-white P3 fixture with HLG decodes with its tags kept and is
refused in analysis. The core conversion tests cover the accepted matrices, with matrix 10 as
its own variant, and the decoder tests cover its four transfer codes on files.

## What a change would need

Each row is its own OpenSpec change and decision record. An accepted tag needs the standard
clause that defines its signal, a display or reconstruction model and the rule sets it applies
to, a description of behaviour outside the nominal range, and public fixtures with literal
expected values that leave every accepted sample and fixture digest as it is. No row is a
mechanical mapping of a tag to an existing variant.
