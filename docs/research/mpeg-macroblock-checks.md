# MPEG macroblock checks

This inventory supports [issue 166](https://github.com/martinfrancois/seizurecheck/issues/166).
It separates checked values, ignored syntax and context restrictions, and says for each which
test or which reason covers it. It does not establish that every malformed MPEG stream is refused.

## Source and evidence

The original audit inspected FFmpeg 9.0.2 with the helper's patches at
[33c4bb04](https://github.com/martinfrancois/ffmpeg-decode-static/commit/33c4bb04419860f43d7465df248ba98bc693447d).
The patch manifest identifies the modified source files. Function names below
refer to that patched source. Consumer guards refer to
`crates/seizurecheck-decode/src/mpeg_video.rs`.

The helper's [retained motion tests](https://github.com/martinfrancois/ffmpeg-decode-static/blob/39f9359bc4668ef4994abace54c2ffea0359ac89/tests/mpeg-motion-branches.c)
exercise all ten motion-reader call sites. They have 20 invalid component cases,
eight legal negative-vector controls and seven direct helper cases. All 35 pass
against the corrected source. These are production-boundary tests, not complete
streams for every prediction mode. The committed MPEG-1/2 B-picture streams
separately test errors through the public packet/frame API.

The coefficient fixtures cover all four intra/inter readers, forbidden escapes,
unsupported saturation and simple-IDCT arithmetic, accepted boundary values,
serial decoding and slice-thread propagation. Passing these cases does not prove
all constraints in the inventory.

## Zero macroblock quantiser correction

The historical audit at 33c4bb04 found that all three macroblock quantiser-update
branches accepted code zero. The helper subsequently corrected them in
[4dbdfb0](https://github.com/martinfrancois/ffmpeg-decode-static/commit/4dbdfb0ad84c0266583d39d8234d3522a1f5855d),
included in the verified release pinned by `crates/seizurecheck-decode/ffmpeg-pin.toml`.
Under `AV_EF_EXPLODE`, intra, implicit-zero-motion and
explicit-motion updates now return `InvalidData` for zero. Nonzero updates retain
their decoded values. The shared reader covers MPEG-1 and MPEG-2; VCR2 and decoding
without `explode` retain their existing policy. This does not add a macroblock
parser to seizurecheck.

[Helper ADR 0009](https://github.com/martinfrancois/ffmpeg-decode-static/blob/4dbdfb0ad84c0266583d39d8234d3522a1f5855d/docs/adr/0009-reject-zero-macroblock-quantiser.md)
records the normative basis and policy. ISO/IEC 11172-2:1993 sections 2.4.2.7 and
2.4.3.6 define the MPEG-1 update and exclude zero. H.262, February 2000, sections
6.2.5, 6.3.16 and 7.4.2.2, Table 7-6, do so for MPEG-2. Observing acceptance alone
was not the basis for classifying these streams as damaged.

The helper retains 36 packet/frame checks for the three branches, their nonzero
controls, strict and non-strict decoding, and two-slice streams with one and two
threads. Its [48 direct cases](https://github.com/martinfrancois/ffmpeg-decode-static/blob/4dbdfb0ad84c0266583d39d8234d3522a1f5855d/tests/mpeg-quantiser-branches.c)
cover MPEG-1, MPEG-2 linear/nonlinear scale and VCR2 policy. The complete streams
are MPEG-2; the direct cases must not be described as full-stream MPEG-1 coverage.

Consumer regression evidence covers all three MPEG-2 branches as `Damaged`, exit
2 and no fresh JSON or HTML report, with nonzero controls and six measured fixture
pins. The official GNU helper build at aada1fca, with the same patch inputs as
4dbdfb0, passes all 436 fixture digests. Its earlier
coefficient check rejects the existing embedded-zero-escape fixture before the
start-code comparison; the dedicated test requires the exact damaged error and
zero frames. The comparison and its unit tests remain in place.

The pin now names the released archives from 4dbdfb0. All eight archives were
verified against their SHA-256 and SHA3-256 checksums, build revision and embedded
patch bytes. Each helper target passed all 19 smoke groups. That helper evidence
does not replace the consumer's full checks or establish its cross-platform
reference results.

## Forbidden macroblock syntax correction

The rows on later address increments, later MPEG-2 stuffing, skipped macroblocks, the motion
type and the DC difference were open after the quantiser correction.
[ADR 0309](../adr/0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md)
closes them. Complete streams built by hand showed which forbidden syntax FFmpeg 9.0.2 decoded
without an error, and the fourth patch of the helper refuses it under `explode`: dual prime
outside a P picture, a picture that ends in skipped macroblocks, an MPEG-2 intra DC below zero,
an MPEG-1 DC differential of 9 bits or more, and MPEG-2 macroblock stuffing.
[Helper ADR 0010](https://github.com/martinfrancois/ffmpeg-decode-static/blob/main/docs/adr/0010-reject-forbidden-mpeg-macroblock-syntax.md)
names the clauses and the measurements against libmpeg2.

The helper keeps 47 streams and decodes each strict and lenient with one and two slice threads.
The consumer keeps 37 fixtures: 15 that got a verdict before and are `Damaged` now, 4 that were
`Damaged` before through FFmpeg's own checks, and 18 controls. `tests/decode/macroblock_syntax.rs`
and two command tests cover them. The streams are frame pictures. Dual prime in a B field
picture goes through the same check and has no stream of its own.

## Reads and guards

| Value | Decoder or consumer check | Evidence or remaining limit |
| --- | --- | --- |
| Slice quantiser | `mpeg_decode_slice` rejects zero; the consumer also rejects zero in the slice header. | Consumer slice-header tests include zero. Macroblock updates are separate. |
| Extra slice information | The decoder checks termination of the skipped information. | Payload values do not enter reconstruction state. Framing still matters. |
| Initial macroblock address | Invalid VLC and an address outside the row fail. The consumer also checks increment overflow and MPEG-2 stuffing. | Consumer first-column and raster-order tests cover these checks. |
| Later address increments | Invalid VLC, invalid end-of-slice conditions and skips in I pictures fail. Since ADR 0309 an increment that reaches or passes the end of the picture with no macroblock after it fails too. | Fixtures: `damaged-picture-ends-in-skipped-macroblocks-*`, `damaged-skip-past-the-picture-end.*`, and `damaged-skip-short-of-the-picture-end.m2v` for an increment that stops before the end. An MPEG-2 skip or slice over a row end fails through the decoder's count of macroblocks when it decodes on one thread, as seizurecheck does: `damaged-skip-over-a-row-end.m2v`, `damaged-slice-over-a-row-end.m2v`. MPEG-1 allows a skip over a row end: `mpeg1-skip-over-a-row-end.m1v`. |
| Later MPEG-2 stuffing | Since ADR 0309 the stuffing code fails in MPEG-2, before the first and before a later increment. MPEG-1 keeps it. | Fixtures: `damaged-macroblock-stuffing-*.m2v`, with `mpeg2-without-macroblock-stuffing-*` and `mpeg1-macroblock-stuffing-*` as controls. Before the first increment the consumer refused it already. |
| Skipped macroblocks | P skips use zero forward motion; B skips reuse previous motion and reject an intra predecessor. | Fixtures: `damaged-skip-after-an-intra-macroblock-in-a-b-picture.m2v`, and `*-skip-inside-a-row-*` as controls in P and B pictures of both codecs. FFmpeg 9.0.3 still has an open note at a row boundary: `mpeg_decode_mb` in `libavcodec/mpeg12dec.c` asks whether MPEG allows a B skip in the first column at all. MPEG-1 does, where a slice runs over a row end, and seizurecheck decodes such a skip as FFmpeg does: with the motion of the last macroblock of the row above, or an error where that one is intra. MPEG-2 does not, and the skip fails as in the row on later address increments. `mpeg1-at-30-cut-before-a-long-group.m1v` holds B skips over a row end, but its pictures are black, so its digest does not show which motion they take. `mpeg1-skip-over-a-row-end.m1v` holds one in a P picture. |
| Macroblock type | Invalid I codes and invalid P/B VLCs fail in `mpeg_decode_mb`. | Tables restrict the resulting flags. No dedicated malformed-type regression was identified in the retained suites. |
| DCT type | One bit selects either defined layout. Picture flags control its presence. | The consumer checks progressive/frame flag consistency. This does not prove every contextual combination. |
| Macroblock quantiser update | At 33c4bb04, all three reads lacked a zero check. At 4dbdfb0, each rejects zero under the strict MPEG policy. | Maintained helper stream/direct cases and consumer API/CLI regressions cover the correction described above. The consumer pin includes this correction. |
| Concealment field selection | The decoder consumes and discards this bit. | Changing this bit alone does not change reconstruction operands or predictors in this path. |
| Concealment marker | A zero marker logs at INFO; the caller ignores the returned marker value. | The bit has fixed length and does not enter reconstruction arithmetic. It is not a tested refusal, and this says nothing about another decoder's response. |
| Motion type | Zero fails; dual-prime motion in a progressive sequence fails. Since ADR 0309 dual prime outside a P picture fails. | Fixtures: `damaged-dual-prime-in-a-b-picture-*`, with `mpeg2-dual-prime-in-a-p-picture.m2v` and `mpeg2-frame-prediction-in-a-b-picture-*` as controls. Dual prime in a P picture with B pictures between it and its reference is forbidden and not checked: its arithmetic does not use the distance, and FFmpeg and libmpeg2 gave the same frames for `mpeg2-dual-prime-in-a-p-picture-before-a-b-picture.m2v`. |
| Motion field selection | One bit selects a field. | Both scalar values are defined. In a frame picture the bit chooses between the two fields of one reference frame, which are decoded together, so it cannot make a macroblock read a picture other than the one its direction names. Whether that reference frame is in the stream does not depend on the bit. The consumer checks it through the group structure (ADR 0186) and, for B pictures before the second reference picture, through the closed mark (ADR 0299). In a field picture the reference field can be missing or forbidden, and the consumer gives field pictures no verdict (ADR 0186). |
| Coded block pattern | An invalid or zero combined pattern fails after the bounded chroma extension. | Extension bits select block subsets. No dedicated malformed-pattern regression was identified. |
| Motion VLC and callers | Invalid VLC returns `InvalidData`; all ten callers check status separately from the signed vector. | Retained direct cases cover frame, field, 16x8, dual-prime and concealment paths, with negative-vector controls. Public stream cases cover frame-coded MPEG-1/2 B pictures. |
| Motion sign, residual and predictor | The sign is one bit; residual width follows `f_code`; modulo conversion bounds the vector. | Direct cases cover sign, predictor reuse, residual and wrapping. The consumer checks used `f_code` values; the helper alone normalizes zero to one. |
| Dual-prime differential | The complete prefix choices yield zero, plus one or minus one. | There is no unused scalar code. Truncation is a framing question. |
| DC size VLC | The luma and chroma prefix tables are complete for full lookahead. Since ADR 0309 an MPEG-1 differential of 9 bits or more fails: MPEG-1 has the sizes 0 to 8, and the decoder reads both codecs with MPEG-2's table. | Enumerating every nine-bit luma and ten-bit chroma lookahead finds one entry each. Fixture: `damaged-dc-size-9.m1v`. Truncation is separate. |
| DC difference and predictor | The coefficient patch rejects scaled DC outside the supported signed coefficient range, which is the upper end of MPEG-2's range at every precision. Since ADR 0309 an MPEG-2 DC below zero fails. | Fixtures: `damaged-dc-below-zero.m2v`, `damaged-dc-below-zero-at-10-bits.m2v`, `damaged-dc-size-9.m2v`, with `*-dc-edges*` as controls at 8 and 10 bits. An MPEG-1 DC below zero from differentials of 8 bits or fewer is not checked: no rule against it was found, and FFmpeg and libmpeg2 gave the same frames for `mpeg1-dc-below-zero.m1v`. |
| AC run/level VLC | Invalid codes map to a run beyond the scan; all four readers check the scan index. | Escape and accepted-reader cases exist. A dedicated ordinary-VLC and scan-overflow matrix is absent. |
| AC sign and escape run | Both sign-bit values are defined; the six-bit run advances the scan index, which is bounded. | No additional scalar range exists beyond scan overflow. Not every scan boundary has a dedicated test. |
| MPEG-1 escaped level | Decoded zero and minus 256 fail under strict decoding. | Intra/inter zero cases exist. A dedicated minus-256 case and full encoding-form audit remain missing. |
| MPEG-2 escaped level | Encoded zero and minus 2048 fail as damaged. | Zero, reserved-level, intra/inter, slice and paired-field cases exist. A reconstructed coefficient of minus 2048 is a separate legal control. |
| Inverse-quantised AC | Unsupported coefficients are refused before narrowing. | Four-reader large cases and accepted endpoints exist; the 11258 example is retained. This is refusal, not normative saturation. |
| Mismatch control | The decoder toggles the low bit of coefficient 63. | Toggling this bit preserves the signed coefficient range. It introduces no new input value. |
| Simple IDCT | Wide preflight checks row storage, x86 rounding and column arithmetic under the documented strict/simple/full-resolution policy. | Overflow cases and supported controls pass across native, scalar and SSE2 dispatch where available. Other transforms are outside this contract. |

## Framing and propagation

Padded bit reads do not prove that a truncated stream receives a verdict. The
slice decoder checks overread, and the consumer separately checks headers, slice
order, the first macroblock and zero tails. Conversely, the coefficient suite
does not test every truncation position.

Macroblock errors propagate through serial slices and collected slice-worker
results. Both worker-drain call sites check the result, including the boundary
between paired fields. The paired-field coefficient regression covers the error
that was previously lost at the second picture header.

The D-10, MXF and m704 end-of-picture exceptions concern bits after the expected
macroblocks. ADR 0183 records them. Those trailing bits do not enter already
reconstructed pictures; omitted or replaced pictures are a separate problem.

## Completion boundary

The retained motion cases cover the motion-reader requirement of issue 166. The
zero macroblock quantiser correction and the forbidden-syntax correction have
maintained helper and consumer regression evidence, and the released helper is
pinned. Every value above that the decoder takes without a check now names a
test, or the reason why the value cannot change a picture, or, for the two
combinations left unchecked, the measurement that two decoders show the same
frames. The concealment bits keep their data-flow reasons, not demonstrated
refusals. Where the decoder has a check and the suites hold no stream of their
own for it, as for an invalid macroblock type, an invalid coded block pattern
and parts of the AC readers, the row says so.

This inventory covers the values FFmpeg's macroblock decoder reads. It is not a
proof of conformance: a rule of the standards that no row names is not checked.
