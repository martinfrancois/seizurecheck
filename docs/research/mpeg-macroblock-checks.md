# MPEG macroblock checks

This inventory supports [issue 166](https://github.com/martinfrancois/psecheck/issues/166).
It separates checked values, ignored syntax and unresolved context restrictions.
It does not establish that every malformed MPEG stream is refused.

## Source and evidence

The original audit inspected FFmpeg 9.0.2 with the helper's patches at
[33c4bb04](https://github.com/martinfrancois/ffmpeg-decode-static/commit/33c4bb04419860f43d7465df248ba98bc693447d).
The patch manifest identifies the modified source files. Function names below
refer to that patched source. Consumer guards refer to
`crates/psecheck-decode/src/mpeg_video.rs`.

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
included in the verified release pinned by `crates/psecheck-decode/ffmpeg-pin.toml`.
Under `AV_EF_EXPLODE`, intra, implicit-zero-motion and
explicit-motion updates now return `InvalidData` for zero. Nonzero updates retain
their decoded values. The shared reader covers MPEG-1 and MPEG-2; VCR2 and decoding
without `explode` retain their existing policy. This does not add a macroblock
parser to psecheck.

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

## Reads and guards

| Value | Decoder or consumer check | Evidence or remaining limit |
| --- | --- | --- |
| Slice quantiser | `mpeg_decode_slice` rejects zero; the consumer also rejects zero in the slice header. | Consumer slice-header tests include zero. Macroblock updates are separate. |
| Extra slice information | The decoder checks termination of the skipped information. | Payload values do not enter reconstruction state. Framing still matters. |
| Initial macroblock address | Invalid VLC and an address outside the row fail. The consumer also checks increment overflow and MPEG-2 stuffing. | Consumer first-column and raster-order tests cover these checks. |
| Later address increments | Invalid VLC, invalid end-of-slice conditions and skips in I pictures fail. | Cross-row and final-macroblock skip constraints remain incompletely verified. |
| Later MPEG-2 stuffing | The decoder consumes stuffing without a codec-specific refusal. | Removing only this code leaves reconstruction state unchanged. This is a data-flow reason, not a tested damaged-file refusal. |
| Skipped macroblocks | P skips use zero forward motion; B skips reuse previous motion and reject an intra predecessor. | B skips at a row boundary need further context evidence; the decoder has a FIXME at that boundary. |
| Macroblock type | Invalid I codes and invalid P/B VLCs fail in `mpeg_decode_mb`. | Tables restrict the resulting flags. No dedicated malformed-type regression was identified in the retained suites. |
| DCT type | One bit selects either defined layout. Picture flags control its presence. | The consumer checks progressive/frame flag consistency. This does not prove every contextual combination. |
| Macroblock quantiser update | At 33c4bb04, all three reads lacked a zero check. At 4dbdfb0, each rejects zero under the strict MPEG policy. | Maintained helper stream/direct cases and consumer API/CLI regressions cover the correction described above. The consumer pin includes this correction. |
| Concealment field selection | The decoder consumes and discards this bit. | Changing this bit alone does not change reconstruction operands or predictors in this path. |
| Concealment marker | A zero marker logs at INFO; the caller ignores the returned marker value. | The bit has fixed length and does not enter reconstruction arithmetic. It is not a tested refusal, and this says nothing about another decoder's response. |
| Motion type | Zero fails; dual-prime motion in a progressive sequence fails. | No local P-picture-only guard was found in the dual-prime branch. Admission of a forbidden B-picture combination remains unverified. |
| Motion field selection | One bit selects a field. | Both scalar values are defined. Availability and legality of the reference field remain contextual constraints. |
| Coded block pattern | An invalid or zero combined pattern fails after the bounded chroma extension. | Extension bits select block subsets. No dedicated malformed-pattern regression was identified. |
| Motion VLC and callers | Invalid VLC returns `InvalidData`; all ten callers check status separately from the signed vector. | Retained direct cases cover frame, field, 16x8, dual-prime and concealment paths, with negative-vector controls. Public stream cases cover frame-coded MPEG-1/2 B pictures. |
| Motion sign, residual and predictor | The sign is one bit; residual width follows `f_code`; modulo conversion bounds the vector. | Direct cases cover sign, predictor reuse, residual and wrapping. The consumer checks used `f_code` values; the helper alone normalizes zero to one. |
| Dual-prime differential | The complete prefix choices yield zero, plus one or minus one. | There is no unused scalar code. Truncation is a framing question. |
| DC size VLC | The luma and chroma prefix tables are complete for full lookahead. | Enumerating every nine-bit luma and ten-bit chroma lookahead finds one entry each. Truncation and codec-specific size restrictions are separate. |
| DC difference and predictor | The coefficient patch rejects scaled DC outside the supported signed coefficient range. | Dedicated size/precision and predictor-boundary cases remain missing. The numeric guard is not proof of every syntax restriction. |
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

Issue 166 remains open. The retained motion cases cover its motion-reader
requirement. The zero macroblock quantiser correction has maintained helper and
consumer regression evidence, and the released helper is pinned. Motion-type/picture
compatibility, address-skip boundaries and DC size/precision/encoding constraints still need bounded evidence. Ignored
stuffing and marker syntax have the data-flow reasons above, not demonstrated
refusals. Tests of ordinary pictures or whole footage do not resolve these
specific decoder questions.
