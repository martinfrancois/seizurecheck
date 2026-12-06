# BT.2020 constant-luminance reconstruction

[ADR 0279](../adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md) accepts
H.273 matrix code 10 with the smooth reconstruction curve shared by explicit transfer codes
1, 6, 14 and 15. This note separates the source equations, the project's treatment of
quantized excursions, and the numerical evidence for its implementation.

## Sources and scope

[ITU-T H.273 V4, July 2024][h273], section 8.2 Table 3, defines the shared curve. Section 8.3,
Table 4 and equations 66 to 75 define constant-luminance coding with fixed matrix-10 weights.
Equations 30 to 38 specify narrow/full digital scaling, rounding and stored-code clipping.
The primaries in section 8.1 are an independent property. Matrix 13 instead derives its
weights from chromaticities through equations 39 to 44; it is not an alias for matrix 10.

[ITU-R BT.2020-2, October 2015][bt2020], Tables 3 to 5, describes a BT.2020 system, practical
curve/coefficient approximations and 10/12-bit narrow-range coding. Those system parameters
do not replace H.273's separately signalled properties or restrict seizurecheck to those depths.
The implementation chooses the smooth H.273 constants, not rounded constants selected by the
10-bit or 12-bit transfer-tag names. Transfer codes 1 and 6 use that same H.273 curve.

[ITU-R BT.2100-3, February 2025][bt2100], Tables 6 and 7, describes non-constant-luminance
Y'CbCr and ICtCp as distinct signal representations. It does not identify matrix-10
constant-luminance coding as either representation. The contextual attribution in ADR 0090
is corrected separately from that record's HDR display decisions.

[Matroska RFC 9559][matroska], sections 5.1.4.1.28.17, .18 and .25 to .27, provides matrix,
bit-depth, range, transfer and primaries fields. [FFV1 RFC 9043][ffv1], sections 3.7.1 and
4.2.5 to 4.2.9, supplies Y/C planes, component depth and subsampling fields. These support
reproducible lossless test fixtures; a tag alone does not prove sample preservation. They
also do not justify an FFV1, Matroska or 4:4:4-only acceptance rule.

Seizurecheck accepts matrix 10 on every otherwise supported planar carrier and chroma layout,
with equal component depths from 8 through 16 and either range. Existing layout checks,
chroma repetition and effective-metadata consistency rules still apply. Supported stated
primaries retain their meaning. Missing primaries use the existing BT.2020 fallback and are
marked unstated. Missing range retains the narrow-range default.

The exact effective transfer tag must be 1, 6, 14 or 15 before it is grouped as
`Transfer::SdrVideo`. An absent transfer or another transfer, including other SDR curves,
sRGB, PQ and HLG, is refused for this matrix. This is the implementation's reconstruction
scope, not a claim that H.273 universally forbids every other combination. The variant
`Matrix::Bt2020Constant` carries this curve contract for core callers; a frame using it
requires `Transfer::SdrVideo`. Packed RGB retains its existing identity-matrix treatment.
Other reconstruction curves, chromaticity-derived code 13 and ICtCp remain work under
[issue 15](https://github.com/martinfrancois/seizurecheck/issues/15).

## Continuous reference

Let f encode a linear component and h invert f. The exact constants satisfy
`alpha = 1 + 5.5 beta` and `4.5 = 0.45 alpha beta^-0.55`. Eliminating alpha gives
`beta^0.55 - 0.55 beta - 0.1 = 0`. Its small root lies between zero and 0.1; the function is
strictly increasing there. The following decimal displays are approximations, not the
constants' definitions:

```text
beta  = 0.01805396851080780733586959258450338361673795319998533089...
alpha = 1.09929682680944294034728275921476860989205874259991931989...
```

On the nonnegative domain, f is linear with slope 4.5 below beta and is
`alpha*x^(9/20) - alpha + 1` above it. Its inverse is `v/4.5` below `4.5*beta` and
`((v+alpha-1)/alpha)^(20/9)` above it. Both value and derivative agree at each knee.
Following the chosen interpretation, extend each power branch above one and evaluate each
curve at the maximum of its input and zero.

Use fixed weights `Kr = 2627/10000`, `Kb = 593/10000`, and `Kg = 6780/10000`. Define
`Nb = f(1-Kb)`, `Pb = 1-f(Kb)`, `Nr = f(1-Kr)`, and `Pr = 1-f(Kr)`. Algebraically undo the
forward transform after removing the digital offsets and spans:

```text
r = y + 2 * (Nr if cr <= 0 else Pr) * cr
b = y + 2 * (Nb if cb <= 0 else Pb) * cb
g = (h(max(0,y)) - Kr*h(max(0,r)) - Kb*h(max(0,b))) / Kg
RGB' = (max(0,r), f(max(0,g)), max(0,b))
```

Equality at zero chroma selects the negative branch, although either factor gives zero.
Red and blue can be returned directly because f and h cancel for their nonnegative inputs.
Green is recovered before rounding any component to a stored RGB code.

For depth n and `s = 2^(n-8)`, narrow normalization uses `(Dy-16s)/(219s)` for y and
`(Dc-128s)/(224s)` for each chroma component. Full normalization uses `Dy/(2^n-1)` and
`(Dc-2^(n-1))/(2^n-1)`. In particular, the full-range chroma midpoint is not half the
maximum code. Final RGB uses the original range and depth, nearest rounding and clipping to
`[0,2^n-1]`. This final RGB quantization is a project choice: the lossy Y/C quantization has
no unique inverse to the original RGB codes.

The linear components in this reconstruction are not display luminance. The resulting RGB
codes enter the existing SDR photometric model, including the rule set's BT.1886 or Ofcom
interpretation. The stated primaries determine that model's luminance weights and
chromaticity. Matrix 10 does not override them with BT.2020 display weights. The h operation
is not a BT.1886 display curve or an HLG OOTF.

## Why the nominal domain is insufficient

An independent 17-by-17-by-17 grid of nominal linear RGB, with each coordinate i/16, was
forward-coded as CL and quantized with H.273 narrow-range rounding. Direct inverse
reconstruction left the nominal curve domain for 806 of 4,913 samples at 10 bits and 841 at
12 bits. The 70- and 90-digit calculations agreed on all stored inputs, domain
classifications and final RGB codes. These are sample measurements, not a global error
bound or a count of malformed files.

These literal 10-bit narrow examples distinguish the reconstruction choices:

| Source linear RGB | Forward CL Y, Cb, Cr | Negative-floor reference RGB | Comparison |
| --- | --- | --- | --- |
| 0, 0, 0.375 | 151, 800, 460 | 64, 64, 596 | Raw R' is about -0.00040433; extending the linear toe below zero instead gives G code 65 |
| 0, 0, 0.125 | 93, 681, 495 | 64, 64, 354 | R' and B' are nominal but recovered linear G is about -0.000099967 |
| 0.0625, 0.25, 1 | 489, 804, 372 | 254, 493, 941 | Raw B' is about 1.000712817; clamping it to one before h changes G to code 494 |
| 0, 0.6875, 1 | 698, 669, 135 | 65, 791, 941 | Reconstructed blue headroom survives final rounding |

Refusing every excursion would reject forward-coded nominal colours. Clamping intermediate
upper values would change green, and clamping final RGB to nominal white would discard SDR
headroom. Flooring negative input while continuing the positive curve is an explicit
interpretation; H.273's nominal equations do not prescribe a complete integer-decoder policy
for every stored-code combination.

A separate implementation supports this interpretation. At zimg commit
`67e0603271c080e22c8429856dd4a8a56587e61e`,
[`CLToRGBOperationC`][zimg-operation] restores nonlinear red and blue, applies the inverse
component curve to them and y, and computes linear green. Its factory requests the
scene-referred curve and produces linear RGB. [`rec_709_oetf` and
`rec_709_inverse_oetf`][zimg-gamma] floor negative input and retain their power branches above
one; a subsequent forward transfer returns nonlinear RGB. This is pinned implementation
behavior, not a normative clipping requirement or a claim that seizurecheck matches zimg's
floating-point results bit for bit.

## Deterministic arithmetic and table certificates

The converter normalizes to signed Q40 and stores the four undoubled factors at Q40:

| Factor | Integer |
| --- | --- |
| Nb | 1066715013211 |
| Pb | 869697671803 |
| Nr | 944613520682 |
| Pr | 546363598013 |

It rounds each doubled factor/chroma product back to Q40 and adds normalized y. The inverse
LUT returns Q28. Green uses the exact weights 10000, 2627 and 593 with denominator 6780,
rounded to Q28; its nonnegative result shifts left 12 bits for the forward LUT. Restored
nonnegative red and blue retain Q40 until final rescaling. Signed intermediate division
rounds nearest with ties toward positive infinity. Products use i128 intermediates.

Each LUT has 65,537 nodes at `i/32768` over [0,2], with nearest-rounded Q28 outputs. A Q40
input selects an interval by shifting right 25 bits; its low 25 bits give the interpolation
fraction. Integer interpolation rounds once to Q28. Tables are built once with `libm`; all
per-sample operations after construction are integer operations.

Independent SHA3-256 pins cover every entry serialized as u32 little-endian, without headers
or padding:

| Table | SHA3-256 |
| --- | --- |
| f | `a286272e7a591ef143b2a3e87f4aa72eea1d4912b4d4234f41701014e502e303` |
| h | `a821c6b86fdfb2c402942061e74fc81a83af690e25c1ab3662626c9a374b3da9` |

The [standalone generator](bt2020-constant-luminance/generate.py) derives the smooth constants
and evaluates every node at 60 and 80 Decimal digits. All 131,074 table integers and four
coefficients agree. The nearest scaled f and h values to a half-integer are respectively
about 0.00001451355 and 0.00001369300 away; their largest 60/80-digit differences are below
`3.55e-51` and `1.78e-50` in those scaled units.

Convergence is supplemented by exact rational certificates. A rational beta bracket has
opposite signs under `beta^11 - ((11*beta+2)/20)^20`, which isolates the small root and bounds
alpha. Every grid node lies outside the knee bracket. Toe values are rational; power-branch
values are compared against both half-integer rounding boundaries through integer powers,
using the appropriate monotonic alpha endpoints. Each comparison is strict. The same method
certifies the coefficients. These certificates establish correctly rounded entries for the
pinned bytes; matching production-table digests connects that premise to the implementation.
They do not establish behavior for an untested platform whose table digest differs.

## Analytic domain and error enclosure

For all stored triples, both ranges and every depth 8 through 16, exact normalized values
satisfy `y <= 80/73` and `|c| <= 4/7`. All factors are positive and at most one; the positive
factors satisfy `Pb < 0.791` and `Pr < 0.5`. Nonzero chroma retains its sign after Q40
rounding. Let `e40 = 2^-41`, `e28 = 2^-29` and `d = 1/32768`.

On [0,2], `h' < 4.5` and `h'' < 2.7`, with the power-branch maxima at two. For f, the
largest slope is 4.5 and the largest curvature magnitude is the right-hand value at beta,
`2.475/beta < 137.5`. The smooth knees give globally Lipschitz first derivatives, so linear
interpolation has error at most `M*d^2/8`, including cells crossing a knee.

These deliberately loose derivative bounds can be checked with rational powers. Set
`a = 1.099`, `p = 20/9`, `q = 1+1/a`. The isolated constants obey `alpha > a` and
`beta > 0.018`. Verify `q^11 < (4.5*a/p)^9` and
`q^2 < (2.7*a^2/(p*(p-1)))^9`. Also, `alpha < 1.09930` yields the positive-factor bounds by
checking `(1-0.791/1.09930)^20 < 0.0593^9` and
`(1-0.5/1.09930)^20 < 0.2627^9`.

Including all specified rounding steps gives:

```text
E_rb  = 2*e40 + 2*(e40 + (4/7)*e40 + e40^2)
E_h   = 2.7*d^2/8 + 2*e28
E_f   = 137.5*d^2/8 + 2*e28
E_hY  = 4.5*e40 + E_h
E_hRB = 4.5*E_rb + E_h
E_g   = (10000*E_hY + 2627*E_hRB + 593*E_hRB)/6780 + e28
E_G'  = 4.5*E_g + E_f
```

E_rb includes normalization, coefficient rounding, their cross term and product rounding.
Each table error includes curvature, half a Q28 unit for entry quantization, and half a unit
for integer interpolation. E_g includes green's division rounding. Flooring is nonexpansive
and the Q28-to-Q40 shift is exact.

There is no circular assumption that every table input is in range. Red and blue are bounded
by `80/73 + 2*Pr*(4/7) + E_rb` and `80/73 + 2*Pb*(4/7) + E_rb`. Nonnegative inverse-table
outputs mean that the subtracted red and blue terms cannot increase green. The rational
check `(1+(80/73-1)/1.099)^20 < 1.21^9` proves `h(80/73) < 1.21`. Green's positive input is
therefore at most `(1.21+E_hY)/0.678 + e28`. Outward-rounded upper bounds are:

| Lookup input | Upper bound |
| --- | --- |
| Y into h | 1.095890410960 |
| R' into h | 1.667318982390 |
| B' into h | 1.999890410962 |
| Linear G into f | 1.784660774786 |

All are below two. Inverse-table outputs for red or blue need not be below two, because those
outputs never enter f in this implementation.

The nonlinear component errors are `E_rb < 2.338701e-12` and `E_G' < 6.359529e-8`.
Multiplication by the largest full-range span, 65535, bounds pre-final-round error by
**0.004168 stored code**. The corresponding 16-bit narrow bound is **0.003566**. Smaller
depths have smaller spans. These are analytic bounds against the continuous negative-floor,
above-one-extension reference for every stored triple, conditional on the certified table
entries and the stated integer operations without overflow.

The bound is not an exact-match promise after rounding. A value near a half-code boundary
can round differently; after the same final rounding and stored-code clipping the results
differ by at most one integer code per component. This is arithmetic-approximation error,
not a bound on Y/C quantization error relative to original RGB, or on a final verdict.

## Reproduction and implementation checks

Python 3.10 or later and its standard library suffice. The generator is optional research
tooling, not a build or CI dependency. It requires an empty output directory outside the
checkout and writes only numerical artifacts there:

```sh
output_dir="$(mktemp -d)"
python3 docs/research/bt2020-constant-luminance/generate.py --output-dir "$output_dir"
cmp "$output_dir/vectors.csv" crates/seizurecheck-core/tests/data/bt2020-constant-vectors.csv
```

The receipt records both precision runs, rounding margins, exact constant brackets, complete
certificate counts, coefficients and table hashes. The two binaries contain 262,148 bytes
each. `vectors.csv` contains 450 direct continuous-reference cases, 25 at each depth/range
combination: endpoints, knees, chroma signs and stored-code extremes. Expected RGB does not
use production functions or the LUT implementation. Nominal RGB sources are genuinely
forward-coded CL; arbitrary stored-code stress cases are labelled separately.

Forward endpoint chroma identities use exact plus/minus one half before quantization. In
full range, negative one half maps to a pre-round code of 0.5 and rounds to 1. Positive one
half maps to max plus 0.5 and clips to max. Decimal division of separately rounded expressions
must not decide these exact ties. Final reference outputs agree at 60 and 80 digits; their
smallest measured half-code margin exceeds 0.0065988.

Implementation checks live in:

* `crates/seizurecheck-core/tests/photometry_tables.rs`,
  `bt2020_constant_curve_tables_match_independent_smooth_functions`, for both complete digests.
* `crates/seizurecheck-core/tests/conversion.rs`, for the 450 literal reference vectors, quantized
  excursions, neutral endpoints, incompatible frame transfers, and existing row layouts.
* `crates/seizurecheck-decode/tests/decode/constant_luminance.rs`,
  `supported_curves_open_and_preserve_constant_luminance_planes`, for four public decoder
  fixtures covering aliases 1/14 at 10-bit narrow range and 6/15 at 12-bit full range. The
  test compares every decoded plane sample and literal RGB row in all three pictures at
  25 Hz. Other cases test refusal
  of absent and incompatible transfer tags.

The converter is `crates/seizurecheck-core/src/conversion/constant_luminance.rs`; exact decoder
selection precedes SDR grouping in `crates/seizurecheck-decode/src/colour.rs`. Fixture coverage
is evidence for those files, not a universal carrier-conformance proof. Full integration,
platform digests and regression checks remain part of the repository's normal CI contract.

[h273]: https://www.itu.int/rec/dologin_pub.asp?id=T-REC-H.273-202407-I!!PDF-E&lang=e&type=items
[bt2020]: https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.2020-2-201510-I!!PDF-E.pdf
[bt2100]: https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.2100-3-202502-I!!PDF-E.pdf
[matroska]: https://www.rfc-editor.org/rfc/rfc9559.html
[ffv1]: https://www.rfc-editor.org/rfc/rfc9043.html
[zimg-operation]: https://github.com/sekrit-twc/zimg/blob/67e0603271c080e22c8429856dd4a8a56587e61e/src/zimg/colorspace/operation_impl.cpp#L160-L223
[zimg-gamma]: https://github.com/sekrit-twc/zimg/blob/67e0603271c080e22c8429856dd4a8a56587e61e/src/zimg/colorspace/gamma.cpp#L63-L87
