# Cinema-white P3 tags and the limits of their interpretation

Source audit, 2026-11-19. Repository baseline `f1635d48a3001c28784c30444c493855be45c555`,
branch `feat/dci-p3`. This note separates source facts, deductions and proposed acceptance
conditions. It does not validate implementation arithmetic or observed display behaviour.

## Conclusion

Recognizing H.273 colour primaries code 11 as cinema-white P3 is justified. Treating that tag
as an instruction to render at 48 cd/m² with gamma 2.6 is not. Transfer, matrix and range need
their own interpretation. Recognition also does not establish that every combination is a
standardized television or cinema system.

For independently tagged RGB, the evidence supports retaining the existing SDR display
assumptions as explicit project interpretations and using PQ's native-white absolute scaling.
The same unconditional conclusion is not justified for HLG display light. Its component
nonlinearity is defined, but substituting cinema-white P3 into the BT.2100 rendering requires
an additional interpretation. Adoption should distinguish these cases.

## H.273 facts

The complete official [H.273 V4, July 2024 PDF][h273] was inspected, including scope,
references, sections 7.1–7.3, sections 8.1–8.3, all continuations of Tables 2–4, and their notes.
The following are paraphrases.

| Property | Evidence |
| --- | --- |
| Primaries | Section 8.1, Table 2: code 11 has R `.680,.320`, G `.265,.690`, B `.150,.060`, white `.314,.351`. Code 12 shares RGB chromaticities but uses D65 `.3127,.3290`. SMPTE references occupy the informative remarks column. |
| Transfer | Section 8.2, Table 3: codes 16, 17 and 18 identify PQ, ST 428-1 and HLG respectively. Code 17 contains the 2.6 exponent, 48/52.37 scaling and ordinary 48 cd/m² reference. Code 18 specifies a source-light OETF. |
| Matrix | Section 8.3, Table 4: code 0 is identity. Fixed-coefficient matrices differ from chromaticity-derived codes 12/13. XYZ is primaries code 10 in section 8.1, Table 2. |
| Range | Section 8.3, equations 27–38: `VideoFullRangeFlag` selects scaling and offsets, including for RGB. |
| Combinations | Section 8.2 note 2 and section 8.3 warn of combination/application restrictions. Transfer 13 depends on matrix; YCgCo depends on depth; ICtCp depends on transfer. Section 7.2 assigns encoding and unspecified defaults to the referencing specification. |

## Cinema projection is a separate contract

**Fact.** [SMPTE RP 431-2:2011][rp431], sections 1, 4–7 and normative Table A.1, specifies
a reference projector and its environment. Section 4 requires DCDM input support; section 7.3
addresses calibration white, and section 7.7 specifies output-referred XYZ transfer behaviour.
Table A.1 gives 48 cd/m² calibration luminance and gamma 2.6. Its introduction explains why
mastering white, calibration white and the reproducible white gamut must be distinguished.
Those requirements apply to that projector contract.

**Inference.** The informative RP 431-2 association in a primaries row does not import this
entire projector contract into an independently tagged RGB signal. Doing so would overwrite
its stated transfer and invent viewing conditions. Conversely, recognizing P3 RGB does not
establish DCDM input support. XYZ and the ST 428-1 transfer remain distinct acceptance questions.

## Which transfer interpretations survive?

### SDR

**Repository fact.** [ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md)
and [the photometry specification](../../openspec/specs/photometry/spec.md) choose display
models by transfer and rule set. The project already treats those choices as interpretations.
It does not reproduce every tagged SDR OETF's inverse as the display curve.

**Source fact.** [ITU-T H Supplement 19, April 2021][sup19], section 5, discusses commonly
used combinations rather than an exhaustive validity list. Section 7.2.2, Table 3, associates
SDR video with BT.709 transfer and a BT.1886 display assumption. Annex A, Table A.1, even records
P3-D65 with BT.709 transfer and matrix 6 as a combination used outside an industry-standard
system. That example concerns code 12, not code 11.

**Recommendation.** Existing SDR interpretations MAY be extended to explicitly tagged code-11
RGB if the adoption decision explicitly retains their assumed display and uses the stated
white point for colour measurements. Describe this as a project interpretation. Neither a
cinema projector nor an sRGB/BT.709 system-conformance claim follows. Missing transfer metadata
is a separate defaulting decision, not evidence for gamma 2.6 or any other curve.

### PQ

**Fact.** [SMPTE ST 2084:2014, reaffirmed 2017][st2084], sections 3.1, 4.1–4.3 and 5,
defines component linearization and absolute scaling. Section 4.3 defines luminance at a
linear additive system's native white when its components have equal normalized values.
It does not fix that native white to D65. Annex A separately illustrates full, SDI and narrow
code-value mappings. Section 4.4 still requires a defined reference viewing environment.

**Inference and recommendation.** Independently tagged P3 RGB with PQ has a defensible
absolute-light interpretation using its own native-white primary matrix. Retain the existing
PQ scale; do not substitute cinema's 48 cd/m². This does not make the signal a BT.2100 system
or predict a tone-mapping player. Existing clipping and metadata policies remain project
choices, not new consequences of accepting code 11.

### HLG

**Fact.** [BT.2100-2, July 2018][bt2100-2], the edition referenced by H.273, and
[BT.2100-3, February 2025][bt2100-3], both specify BT.2020 primaries and D65 in Table 2.
Table 5 supplies the HLG OETF, OOTF and EOTF. Its OOTF uses scene luminance weighted
`.2627, .6780, .0593`; its reference system gamma is 1.2 at a nominal 1,000 cd/m² display
peak. This is more than an inverse component OETF. The current edition's Table 3 also
specifies D65 surround conditions. No alternative cinema-white P3 rendering is specified
in these provisions.

**Corroborating historical fact.** [ARIB STD-B67 version 1.0][arib67], sections 1.1–2.3
and Tables 1–3, recommends BT.2020/D65 system colorimetry, defines the component OETF and
provides digital representation. It does not supply a cinema-white P3 display model.
Version 2.0 was not retrieved successfully, so this audit does not claim to establish its
complete requirements.

**Exact gap.** Inverting code 18 recovers normalized source components. It does not settle
how cinema-white source light becomes display light in a D65 reference environment.
Using P3 luminance weights in the existing 1,000 cd/m², gamma-1.2 calculation extends the
BT.2100 OOTF beyond its stated system colorimetry. Keeping BT.2020 weights on P3 components
would instead misidentify their scene luminance. Neither route establishes normative
BT.2100 conformance.

**Recommendation.** Do not present automatic HLG acceptance as fully established by the
primaries table. Either defer this combination or explicitly adopt and disclose a rendering
interpretation, including its white-point treatment, before enabling it. Mathematical
applicability of the component curve is not proof of the complete display model. The sources
reviewed do not establish a universal H.273 prohibition on code 11 plus code 18 either.

## White point and chromatic adaptation

**Fact.** [SMPTE EG 432-1:2010][eg432], section 7.2 and informative Annex K, derives an
RGB-to-XYZ normalized primary matrix from the primary chromaticities and the selected white,
with white normalized to unit Y. Section 7.3 applies the method to the reference projector.
Informative Annex H distinguishes encoding white, projector white and scene-dependent
adaptive white. Those whites need not coincide.

**Inference and recommendation.** A native-white RGB-to-XYZ conversion describes the stated
colour stimulus; it does not perform chromatic adaptation to D65. The adoption decision MUST
state whether measurements retain native-white colourimetry. An adaptation model needs a
separate reason and specified transform. Silently substituting D65 loses the distinction
between codes 11 and 12.

The earlier red-region argument over five D65 primary sets does not prove anything about the
new set merely because the core accepts a positive matrix. Any result that depends on that
argument needs a fresh calculation for cinema-white P3. This audit supplies no such proof.

## Acceptance boundary for the implementation decision

The proposed change SHOULD recognize a distinct primary set while retaining independently
supported transfer, matrix and range handling. It MUST NOT reinterpret ST 428-1 or XYZ as
supported P3 RGB, infer full range from P3, or describe every expressible tuple as conforming
to a named system. Matrix conversion and photometric luminance weights serve different jobs.
Existing refusal of unsupported matrix/depth combinations should remain in force.

The normative code-point definitions justify interpretation of explicitly tagged components.
They do not prove every carrier permits a proposed tuple. Codec/container profiles and actual
metadata agreement still require validation for each admitted input path. Mastering-display
P3 metadata is also not proof of code-11 encoding: Supplement 19 section 6 explicitly describes
smaller mastering volumes carried inside BT.2020/BT.2100 signal volumes.

Adoption requires a new ADR narrowing the D65 derivation in
[ADR 0057](../adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md)
and the applicable exclusions in ADRs 0075, 0090 and 0249, plus an OpenSpec change. HLG needs
the additional decision above. This source audit neither changes those contracts nor verifies
implementation, tests, player interoperability or new red-region bounds.

[h273]: https://www.itu.int/rec/dologin_pub.asp?id=T-REC-H.273-202407-I!!PDF-E&lang=e&type=items
[rp431]: https://pub.smpte.org/latest/rp431-2/rp0431-2-2011.pdf
[eg432]: https://pub.smpte.org/pub/eg432-1/eg0432-1-2010.pdf
[st2084]: https://pub.smpte.org/pub/st2084/st2084-2014.pdf
[bt2100-2]: https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.2100-2-201807-S!!PDF-E.pdf
[bt2100-3]: https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.2100-3-202502-I!!PDF-E.pdf
[sup19]: https://www.itu.int/rec/dologin_pub.asp?id=T-REC-H.Sup19-202104-I!!PDF-E&lang=e&type=items
[arib67]: https://www.arib.or.jp/english/html/overview/doc/2-STD-B67v1_0.pdf
