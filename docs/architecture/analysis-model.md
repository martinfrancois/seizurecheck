# Analysis model

How seizurecheck measures flashes, red flashes and scene changes, and how a measurement becomes a
verdict. This page is the design the analysis code in `seizurecheck-core` implements. A maintainer can
implement the analysis from it, or audit the code against it, with no other source than the
standards themselves.

Status: written as the design before the analysis code, and corrected against the code since.
`seizurecheck-core` implements the luminance flashes and the red flashes of ITU-R BT.1702-3, Ofcom, ISO
9241-391, WCAG 2.3.1, the Trace Center 2024 proposal and the NHK/JBA guideline on SDR and HDR
content, with the viewing condition and the windows, under the NHK/JBA guideline the relaxed tier
with its warning and the scene changes, and under ITU-R, Ofcom and ISO the warning for extended
flashing. A throwaway prototype, which is not in the repository, tested every choice on this page
that Trace's test media can test. [Trace test media](../research/trace-test-media.md) holds its
results. The Trace tests in `crates/seizurecheck-core/tests/flash/trace.rs` check the same choices on
the code of today. Where a bullet below compares a choice with an alternative by its agreement
with Trace's lists, the counts are the prototype's, out of 137 of 138 broadcast expectations and
172 of 176 of the proposal's. The code of today agrees with 131 and 166, because
[ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)
lists twelve more as not met. Regular patterns are out of scope here and have their own page, the
[pattern model](pattern-model.md); the section on the shape of the core says what this design
leaves ready for them.

What each standard says, clause by clause, is in the digests under [standards](../standards/).
The published sources for each gap are in
[flash measurement details](../research/flash-measurement-details.md) and
[red flash definitions](../research/red-flash-definitions.md). This page says what seizurecheck does
with them.

## How to read this page

- A **rule set** holds the limits seizurecheck checks for one standard, as data: thresholds, clause
  references and interpretations. There are six: ITU-R BT.1702-3, Ofcom Guidance Notes Section 2
  Annex 1 (issue of 18 July 2017), ISO 9241-391:2016, WCAG 2.2
  Success Criterion 2.3.1, the NHK/JBA guideline as revised on 1 April 2020, and the Trace Center
  2024 proposal, which is a proposal and not a standard.
- Every interpretation names the step of the
  [four-step procedure](../adr/0015-four-step-procedure-for-interpretations.md) that decided it.
  Step 1 takes a published source in a fixed order: (1a) another standard's number for the same
  thing, (1b) what Trace's test videos expect, (1c) what a broadcaster or tool maker has
  published, (1d) peer-reviewed science. Step 2 measures candidate values on the reference set.
  When no step answers, the stricter reading applies. A standard's own text comes before all of
  these: where the text states a number or a boundary, the text decides, also against the
  published behaviour of other tools
  ([ADR 0008](../adr/0008-standards-text-decides-over-harding.md)), and each rule set keeps the
  boundaries of its own text
  ([ADR 0017](../adr/0017-each-rule-set-keeps-its-own-boundaries.md)).
- Luminance is in cd/m2 on the screen a standard assumes. Time is exact: every frame has a
  presentation timestamp as a rational number of seconds, and no step rounds it.
- "Clause" columns cite where a number comes from. ISO 9241-391 is restated in our own words with
  clause numbers of the 2016 text and never quoted.

## The pipeline in one pass

Each decoded frame goes through these stages once. All rule sets are evaluated in the same pass.

```text
frame (code values, timestamp, colour description)
  -> colour conversion        integer Y'CbCr to R'G'B' where needed
  -> photometry               per photometric model: luminance, red and black flags, u'v'
  -> transition detection     per pixel, per detector: luminance and red transitions
  -> counting                 per pixel, per detector: runs of transitions in the last second
  -> flash area               per rule set: which pixels exceed the limit, and how much area
  -> events                   per rule set: failures and warnings with time, place and numbers
  -> verdict                  per rule set: fail if any failure, else pass, and the verdict
                               under the lenient readings seizurecheck evaluates
```

Three stages before photometry are places in this design that the code does not have:
de-interlacing, spatial pre-filtering and motion compensation. No stage, type or function stands
for them; the comment on `Analyzer::push` says where they would go.
[Open points](#open-points-for-measurement-on-real-footage) says why they are open.

The verdict under the lenient readings is the verdict with each lenient reading that seizurecheck
evaluates read in place of the one it applies, all together
([ADR 0165](../adr/0165-a-failure-says-which-interpretations-it-rests-on.md)). It never changes
the verdict. [Shape of the core](#shape-of-the-core) says what a failure holds for it.

Colour conversion, photometry, detection, counting and the flash area of the whole frame run on
bands of 16 rows, and so do the sums over the whole frame that admission and the windows need
([ADR 0181](../adr/0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md))
and the pattern detector's per-pixel steps
([ADR 0182](../adr/0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md)).
[Numbers and determinism](#numbers-and-determinism) says how the bands keep a result the same on
any number of threads.

A **photometric model** maps stored colour values to screen luminance and chromaticity. Rule sets
that share a photometric model share its output. A **detector** is one combination of photometric
model, critical difference, time limit, merge interval and admission rule. The admission rule says
which transitions reach the count: all of them, those that pass WCAG's fine-pattern test, or those
that pass the Trace synchrony gate. Rule sets with equal detector parameters share one detector
and its per-pixel state. For sRGB content, ITU-R and Ofcom share one detector. ISO differs by its
merge interval and WCAG by its fine-pattern test. Both find the same transitions as ITU-R and
Ofcom, share that step with them, and keep their own counts. ISO's count is the one of ITU-R and
Ofcom until a frame comes within its merge interval of the frame before, so it counts on its own
only from that frame on. NHK/JBA has its own critical difference on SDR content, because its SDR
rule names no limit for the darker state, and adds its strength and scene-change tests. On PQ and
HLG content its critical difference is the one of ITU-R, so the two find their transitions in one
step there and count them in one set of rings. The Trace proposal has its own critical difference
and its synchrony gate. [ADR 0123](../adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md)
says when two rule sets share a count.

## Photometric model

Decision records: [ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md)
and, for content that states a display gamma of 2.2,
[ADR 0332](../adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md).

### Which display each rule set assumes

| Content | ITU-R BT.1702-3 | Ofcom | ISO 9241-391 | WCAG 2.2 | Trace 2024 | NHK/JBA |
| --- | --- | --- | --- | --- | --- | --- |
| sRGB, and RGB or an animated image without a tag | sRGB, white at 200 cd/m2 | sRGB, 200 | sRGB, 200 | sRGB relative luminance | sRGB relative luminance | sRGB, 200 |
| SDR video (BT.709, BT.601, BT.2020 SDR) | BT.1886, gamma 2.4, white 200, black 0 | Ofcom table model | Ofcom table model | BT.1886 as ITU-R | BT.1886 as ITU-R | BT.1886 as ITU-R |
| Content that states a display gamma of 2.2 (H.273 transfer code 4) | 2.2 power, white 200, black 0 | Ofcom table model | Ofcom table model | 2.2 power as ITU-R | 2.2 power as ITU-R | 2.2 power as ITU-R |
| PQ (SMPTE ST 2084) | absolute, up to 10,000 cd/m2 | as ITU-R, with its HDR limits | as ITU-R, with its HDR limits | as ITU-R | as ITU-R, reference white 200 | as ITU-R, HDR reading |
| HLG (BT.2100) | display with peak 1,000 cd/m2, system gamma 1.2 | as ITU-R, with its HDR limits | as ITU-R, with its HDR limits | as ITU-R | as ITU-R, reference white 200 | as ITU-R, HDR reading |

Cinema-white P3 uses its native white x = 0.314, y = 0.351 with the existing SDR assumptions
and PQ absolute scale. The HLG row excludes cinema-white P3: analysis setup refuses that
combination before detector allocation pending a justified display model. Decoding preserves
its tags. [ADR 0278](../adr/0278-cinema-white-p3-keeps-independent-colour-tags.md) records this boundary.
Primaries do not imply 48 cd/m2, gamma 2.6, XYZ storage or full range.

sRGB content is a file whose transfer function is tagged as sRGB (IEC 61966-2-1), or RGB without
a tag, or an animated image without one. SDR video is a file tagged with the BT.709, BT.601 or
BT.2020 SDR transfer function, with SMPTE 240M, or a video of Y'CbCr without a tag. Content that states a display gamma of 2.2 or 2.8 is a file
with transfer code 4 or 5 of ITU-T H.273. A PNG whose `gAMA` chunk states a gamma, such as 1 / 1.8
or 1 / 2.2, with no `iCCP` chunk before its picture data and no transfer tag from an `sRGB` or
`cICP` chunk, is a PNG that states a gamma: it is measured with a power of 1 / gamma under every
rule set, and again on the sRGB curve
([ADR 0441](../adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md)).

Where the numbers come from:

- sRGB content uses the sRGB transfer function under every rule set. Decided by step 1b. All
  346 Trace definitions are sRGB, and their expected results for ITU-R, Ofcom and ISO only come
  out with sRGB decoding scaled to 200 cd/m2: 137 of 138 agree, against 110 with a pure 2.2 power
  and 105 with a pure 2.4 power. Example: the greys 177 and 194 differ by 19.96 cd/m2 with sRGB
  (no transition, as Trace expects), by 20.02 with a 2.2 power and by 20.50 with a 2.4 power.
  WCAG defines relative luminance with the sRGB formula in its own text, and 10% of the maximum
  equals 20 cd/m2 at 200 cd/m2 white, so the two scales hold the same numbers.
- SDR video under ITU-R uses BT.1886. ITU-R BT.1702-3 Annex 2 Table 1 maps a 10-bit code
  value `D` through `V = (D - 64) / 876` and BT.1886 with white 200 cd/m2 and black 0. Checks
  against the table's notes: code 400 gives 20.06, code 863 gives 160.37, code 940 gives 200.
- SDR video under Ofcom uses Ofcom's own table. Annex 1 footnote 1 says a gamma of 2.2 may be
  assumed and footnote 2 sets peak white to 200 cd/m2, but the published voltage table is not a
  pure 2.2 power: it lists 0.1 cd/m2 at 0 mV and 20.1 at 234 mV, where a pure power gives 0 and
  18.0. The curve `L = 200 * ((v + 19) / 719) ^ 2.2`, with `v` in millivolts from 0 to 700,
  reproduces 30 of the table's 31 rows after rounding to 0.1 cd/m2, with a largest error of
  0.19 cd/m2. A pure 2.2 power, a pure 2.4 power, sRGB and BT.1886 with a 0.1 cd/m2 black level
  each reproduce at most 3 rows. seizurecheck uses the fitted curve, with `v = 700 * V`.
- Content that states a display gamma of 2.2 is measured with `L = 200 * V ^ 2.2` under ITU-R,
  WCAG, the Trace proposal and NHK/JBA: the display the file states, with the white and the black
  of BT.1886 in ITU-R's table. The 8-bit full-range grey 89 is 19.74 cd/m2 and 90 is 20.23. A 2.4
  power would read the middle greys darker than that display shows them and pass flashes it
  shows. Under Ofcom and ISO such content keeps the Ofcom table model, which rests on a gamma of
  2.2. Content that states a display gamma of 2.8 is measured with `L = 200 * V ^ 2.8` under the
  same four rule sets and with the Ofcom table model under Ofcom and ISO. Both are measured again
  on the BT.1886 display of a television, and a rule set fails when either measurement fails
  ([ADR 0433](../adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md)).
- ISO 9241-391 uses the Ofcom table model for SDR video. Its informative Annex F gives the
  typical relation of luminance against signal voltage as the same 31-row table as Ofcom's, and
  says it can be used. The flash limits and the 200 cd/m2 screen are the same as Ofcom's.
- WCAG, the Trace proposal and NHK/JBA follow ITU-R for video. WCAG's Understanding page for
  2.3.1 sends content outside sRGB to the ITU-R limits. The Trace proposal names BT.1886 at
  200 cd/m2 for SDR television. NHK/JBA note 1 sets the same nominal peaks as ITU-R: 200 cd/m2 for
  SDR, 1,000 for HLG and 10,000 for PQ.
- Ofcom and ISO have no rule for HDR, and both state their limits for a screen of 200 cd/m2.
  Their limits are written in cd/m2, so seizurecheck applies them to the displayed luminance of
  HDR content, and where the darker state is at 160 cd/m2 or more it takes the limit ITU-R
  BT.1702-3 gives HDR programmes, a Michelson contrast of more than 1/17. Decided by step 1a:
  ITU-R has the same 20 and 160 cd/m2 and is the text that extends them to HDR
  ([ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md)). The
  report says that the limit comes from ITU-R.
- A file without colour tags is read as sRGB when it stores RGB, and as SDR video when it
  stores Y'CbCr: BT.709 matrix above 576 lines, BT.601 otherwise, narrow range. This is what
  FFmpeg-based players do with such files (step 1c). An animated image without colour tags is read as
  sRGB whatever it stores, with the BT.601 matrix for Y'CbCr, as its formats and the browsers have it
  ([ADR 0562](../adr/0562-an-animated-image-without-colour-tags-is-read-as-srgb.md)). The
  report lists this as an interpretation whenever it applied.
- Bit depth and range. `V` comes from the code value at the file's bit depth `n`. Narrow
  range: `V = (D - 64 * 2^(n-10)) / (876 * 2^(n-10))`, clamped to at least 0 and allowed to exceed
  1 up to the highest code. Full range: `V = D / (2^n - 1)`. PQ and HLG take a level above 1 as
  1, so a code value above nominal peak shows nominal peak, and their mastering-display and
  content-light-level metadata change nothing
  ([ADR 0090](../adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md)).

### What photometry produces per pixel

| Value | Type | Unit | Used for |
| --- | --- | --- | --- |
| `L` | unsigned 32 bit | 1/65,536 cd/m2 | luminance transitions |
| `red` | 1 bit | saturated red or not | red transitions |
| `black` | 1 bit | no light at all | red transitions |
| `4X`, `9Y`, `d` | unsigned 64 bit each | the numerators and the denominator of u' and v' | red transitions |

The steps, all in integers ([ADR
0053](../adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)):

1. Convert Y'CbCr to R'G'B' when the frame is not RGB, with the matrix and range of the colour
   description. The result keeps the bit depth and range of the file ([ADR
   0058](../adr/0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md)). Each pixel
   takes the chroma sample at its column and row divided by the layout's block size, rounded
   down. Blocks are two by one for 4:2:2, two by two for 4:2:0, four by one for 4:1:1, four by
   four for 4:1:0 and one by two for 4:4:0. No chroma value is interpolated ([ADR
   0056](../adr/0056-repeat-subsampled-chroma-samples.md), [ADR
   0246](../adr/0246-read-additional-chroma-layouts-with-sample-repetition.md)).

   BT.2020 constant luminance uses the reconstruction curve carried by
   `Matrix::Bt2020Constant`, with explicit decoded transfer code 1, 6, 14 or 15 and SDR-video
   transfer on core frames. It restores nonlinear red and blue, recovers linear green, then
   encodes green before final RGB rounding. Negative curve inputs become zero; positive
   headroom remains until stored-code clipping. The Q40/Q28 inverse has pre-round error below
   0.004168 code for every supported depth and range, with at most one final integer-code
   difference from the continuous reference. This reconstruction is separate from the
   display lookup in step 2 and keeps the stated primaries independent.
   [ADR 0279](../adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md) and the
   [numerical research](../research/bt2020-constant-luminance.md) give the scope and bound.
2. Look each of R', G', B' up in the table of the photometric model. The table has one entry per
   code value at the file's bit depth. An entry is the light of that component in units of
   1/65,536 cd/m2 for a white of that level: entry = round(peak * EOTF(V) * 65,536).
3. `L = (wR * R + wG * G + wB * B + 32,768) >> 16`, with the luminance weights of the content's
   primaries as integers that sum to 65,536. For BT.709 and sRGB primaries the weights are 13,933,
   46,871 and 4,732 (0.2126, 0.7152, 0.0722). These are the weights as the standards print them,
   not the middle row of the matrix in step 5 ([ADR
   0057](../adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md)).
4. `black = (R + G + B == 0)` and `red = R > 0 and R >= 4 * (G + B)`, on the linear values of
   step 2. The red test is R/(R+G+B) >= 0.8 without a division. Black has no red share and is
   not a saturated red. Content in 625-line, P3 and BT.2020 primaries gets a second flag from
   the same test on its light in BT.709 primaries, which comes from a 3 by 3 matrix in units of
   1/65,536 and can be below zero
   ([ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md)).
5. A black pixel has no chromaticity, and photometry gives it no `u` and `v`. Otherwise `X`, `Y`,
   `Z` come from the linear values with the integer matrix of the content's primaries, in units of
   1/65,536. For BT.709 and sRGB primaries it is the matrix of WCAG's Understanding page for
   2.3.1. Then `d = X + 15 * Y + 3 * Z`, and u' and v' are the exact fractions `4 * X / d` and
   `9 * Y / d`. A distance is compared on them: over the common denominator `d1 * d2` of two
   colours, the squared differences of the numerators against the limit, cross-multiplied in
   256 bits ([ADR 0210](../adr/0210-red-distances-are-compared-on-the-exact-fractions.md)).
   For reading, `u = round(4 * X * 65,536 / d)` and `v = round(9 * Y * 65,536 / d)`, rounding
   half up; no comparison uses them.

Cinema-white P3 uses the native-white integer XYZ matrix
`29175 18162 11291 / 13729 47290 4516 / 0 3084 59464` and luminance weights
`13729, 47291, 4516`. There is no adaptation to D65. Green's luminance weight makes the sum
65536; the matrix Y row stays independently rounded. The existing five primary sets, transfer
tables and formulas remain unchanged. ADR 0278 gives the independent saturated-red region
bound of approximately 0.1762222927, below 0.2, for this matrix and nonnegative linear RGB.
That bound is for the red share in the content's own primaries. Under the second red test of
ADR 0334 the region of saturated reds reaches about 0.1997, still below 0.2.
That geometric bound does not settle other temporal red-flash issues.

For primary sets admitted to HLG analysis, HLG needs one more step because its display light
depends on the pixel's own luminance. The system gamma is applied through a second table
indexed by scene luminance
([ADR 0090](../adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md)).
The table of step 2 holds scene light, the inverse of the HLG curve, in units of 2^-24 of nominal
peak and at most 1. Step 3 gives the scene luminance `Ys` in the same units. A second table holds
`G[i] = round(1,000 * 65,536 * (i / 65,536) ^ 1.2)` for `i` from 0 to 65,536. With
`i = Ys >> 8`, the display luminance is
`G[i] + (((G[i + 1] - G[i]) * (Ys & 255) + 128) >> 8)`. Steps 4 and 5 use the scene light: the
system gamma scales the three components by one factor, which cancels in the red share and in u'
and v'. PQ needs no extra step: its table holds the absolute luminance of each component, up to
10,000 cd/m2, 655,360,000 units.

Worked example, sRGB content, 8 bit:

| Colour | L (cd/m2) | Red share | red | u' | v' |
| --- | --- | --- | --- | --- | --- |
| (64, 64, 64) | 10.25 | 0.333 | no | 0.1978 | 0.4683 |
| (90, 90, 90) | 20.45 | 0.333 | no | 0.1978 | 0.4683 |
| (205, 78, 78) | 37.96 | 0.8003 | yes | 0.3425 | 0.4995 |
| (204, 78, 78) | 37.67 | 0.7985 | no | 0.3417 | 0.4994 |
| (60, 132, 132) | 38.26 | 0.0892 | no | 0.1521 | 0.4585 |
| (255, 0, 0) | 42.52 | 1.000 | yes | 0.4507 | 0.5229 |
| (0, 0, 0) | 0.00 | none | no | none | none |

## Transition detection

Decision record:
[ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md).

A luminance transition exists at frame `k` of a pixel when the luminance reaches a new high or low
that differs from an earlier sample by at least the critical difference. The earlier samples are
the frames at most 66 ms old and the frame before the oldest of them. A screen shows a frame until
the next one replaces it, so that frame is the picture that was on screen when the 66 ms began: a
change counts when it reaches the critical difference at most 66 ms after the first frame that
shows it. "New high" means no sample between the two is brighter than the current one. "Reaches"
means the pixel changes at frame `k`: a level that was reached at an earlier frame and only holds
has no transition
([ADR 0071](../adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md)). The
rule applies to the luminance of the Trace proposal and to NHK/JBA scene changes, but not to slow
inversions. The critical difference depends on the rule set.

The luminance flashes of ITU-R, Ofcom, WCAG, ISO and NHK/JBA instead track the preceding turning
point of each pixel, without an age cutoff
([ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)). Plateaus preserve it. Reversals change direction only after reaching the critical
difference from the current extreme, so smaller dips do not hide a larger rise. A changing
sample at a new extreme counts when its difference from the opposite extreme reaches the
critical difference. ITU-R, Ofcom, ISO and NHK/JBA also count luminance transitions under the
algorithm below, apart, and a frame fails a limit when either count breaks it. Their time
ranges analyse from the first input frame to retain older turning points. See
[ADR 0235](../adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md).
The following bounded-history algorithm applies to the luminance of the Trace proposal, to the
second luminance count of ITU-R, Ofcom, ISO and NHK/JBA, and to NHK/JBA scene changes.

```text
lookback = 66 ms

function oldest_sample(k):
    # the frame before the oldest frame at most 66 ms old: the frame on screen when the 66 ms began
    first = the oldest j with t[k] - t[j] <= lookback    # k itself when frame k-1 is older
    return max(first - 1, the first frame)

function luminance_transition(samples, k):
    # samples: this pixel's luminance per frame, with exact timestamps t[]
    if L[k-1] == L[k]: return none      # the pixel did not change at this frame
    lo = none; hi = none
    for j = k-1 down to oldest_sample(k):
        if L[j] > L[k]:
            if lo is set: stop          # a darker sample was found first, then a brighter one
            hi = max(hi, L[j])
        else if L[j] < L[k]:
            if hi is set: stop
            lo = min(lo, L[j])
    if lo is set and critical(lo, L[k]): return RISING
    if hi is set and critical(L[k], hi): return FALLING
    return none
```

`critical(darker, brighter)` is the rule set's critical difference, see the tables under
[Rule sets](#rule-sets). A frame can't be both rising and falling: a rising result needs every
sample since `lo` to be at or below `L[k]`, a falling result needs every sample since `hi` to be
at or above it. Taking the lowest `lo` and the highest `hi` is enough because every critical
difference on this page is easier to meet with a darker `darker` or a brighter `brighter`.

Why this form, and what decided it:

- A transition is found per pixel between a low and a high (WCAG 2.2 note on general flash and
  red flash thresholds; Harding FPA's published description).
- The 66 ms limit applies to sampled red comparisons, to the luminance transitions of the Trace
  proposal, to one of the two luminance counts of ITU-R, Ofcom, ISO and NHK/JBA, and to NHK/JBA
  scene changes (step 1a). Only the Trace proposal states a time limit: a change that takes more
  than 66 ms to reach the critical difference is not a transition. No other standard says how
  slow a change may be, so the luminance flashes of the other five follow adjacent extrema,
  without a limit of time
  ([ADR 0235](../adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md),
  [ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)).
- The 66 ms run from the first frame that shows the change. The proposal takes the number from
  section 6.4.1 and Figure 8 of
  [Jordan and Vanderheiden 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/#S25), where a
  transition "may take place over one or two frames" at 24, 25 and 30 frames per second, over up
  to four at 50 and 60 and up to eight at 120. Measured between the time stamps of two frames, 66
  ms hold one frame less at each of those rates, and a flicker with one blended frame on each
  side passes whatever its swing.
- Trace's lists disagree with the paper in eight videos: `broadcast_30fps_01/f006l034` steps
  0.342, 0.440, 0.539 of relative luminance over two frames. Each step is below 0.1, the total is
  0.197, and the list expects a pass. seizurecheck fails it and lists the eight as not met, see
  [the page on Trace's media](../research/trace-test-media.md). No longer time agrees with more
  of the lists: a detector that adds up changes between a low and a high without a time limit
  fails the same eight.
- The limit is on reaching the critical difference, not on finishing the change. Trace's
  three-level patterns step 0.051, 0.153, 0.258: the first step alone meets the critical
  difference within one frame, and Trace expects these to count.
- Reaching a new extreme instead of adding up the steps is the stricter reading that still
  avoids false alternation: a small dip inside a rise does not hide the rise, and a small rise
  after a fall does not count. This needs exact frame times, see
  [Numbers and determinism](#numbers-and-determinism).

Worked examples with a critical difference of 0.1 below 0.8 (relative luminance), frames numbered
from 0:

| Frame rate | Samples | Transitions |
| --- | --- | --- |
| 30 | 0.051, 0.153, 0.258, 0.051 | rising at 1 and 2, falling at 3 |
| 30 | 0.342, 0.440, 0.539, 0.342 | rising at 2 (0.197 over two frames, 33.3 ms after the first), falling at 3 |
| 30 | 0.30, 0.34, 0.37, 0.40 | none (no two steps reach 0.10, and frame 3 comes 66.7 ms after frame 1) |
| 60 | 0.30, 0.34, 0.37, 0.40 | rising at 3 (0.10, 33.3 ms after the first frame of the rise) |
| 60 | 0.30, 0.325, 0.35, 0.375, 0.40 | rising at 4 (0.10, 50 ms after the first frame of the rise) |
| 60 | 0.30, 0.32, 0.34, 0.36, 0.38, 0.40 | none (frame 5 comes 66.7 ms after frame 1) |
| 60 | 0.30, 0.36, 0.35, 0.41 | rising at 3 (0.11 above the low of 0.30, no brighter sample between) |
| 60 | 0.0, 0.70, 0.58, 0.63 | rising at 1, falling at 2, none at 3 (0.05 above the low of 0.58) |

The frame before is always among the earlier samples, however old it is. So below 15.15 frames
per second, where it is more than 66 ms old, a change between two consecutive frames is a
transition all the same: the screen changes in one step. A rise that takes two frames at 10
frames per second is none, because its second frame comes 100 ms after its first.

A red transition exists at frame `k` when exactly one of the two states is a saturated red and the
two states differ by the rule set's chromaticity distance, or the other state is black. Content
with two red tests is read under each apart. Details under
[Red flashes](#red-flashes).

## Counting

Decision record: [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md).

Each pixel keeps, per detector and per kind (luminance, red), the direction and the time of its
last transition and the times of its most recent runs. A **run** is one or more consecutive
transitions in the same direction, each less than one second after the one before. A run counts
as one transition and is dated by its first member, the frame where the critical difference was
first reached.

```text
limit = 6                      # transitions; a rule set fails above this
ring  = the newest runs of this pixel, each with a direction and a time; as many as the largest
        count a rule set of this detector asks about: limit + 1 = 7, or 11 for NHK/JBA

on transition(t, direction):
    continues = direction == last.direction and last.time > t - 1 s
    last = (direction, t)
    if continues: return                              # same run, nothing new to count
    previous = newest run in ring with this direction
    if merge is set and previous exists and t - previous.time <= merge:
        previous.time = t                             # fast flash, see below; now the newest run
    else:
        push run(direction, time = t), dropping the oldest when the ring is full

count(now) = number of runs in ring with time > now - 1 s
```

"The oldest" is the run with the earliest time. After a merge that is not always the run that
entered the ring first, so the code keeps a ring in the order of its runs' times and moves a
refreshed run to the front.

A pixel exceeds the limit at frame time `now` when `count(now) > limit`. With the limit of 6 that
is seven runs whose first and last are less than one second apart.

What decided each part:

- Transitions must alternate (ITU-R Guideline 1, Ofcom paragraph 3, ISO 3.1 and WCAG all
  define a flash as a pair of opposing changes). Counting every transition without the
  alternation agrees with 124 of 138 broadcast expectations instead of 137.
- A run is dated by its first member (step 1b). `30fps_alternating_01/f001c037` has runs whose
  first members span exactly 30 frames and whose other members would bring the span to 29. Trace
  expects a pass. Counting a run while any member is inside the window agrees with 126 of 138.
  Dating by the last member agrees on the broadcast sets but fails
  `trace24_30fps_area_combo01/04m90c032_04n10f037`.
- The counting window is half open (step 1b). Seven runs spanning exactly 1.000 s pass,
  seven spanning 29 frames at 30 frames per second fail: Trace's `c` patterns put the seventh
  transition 30 frames after the first, the `f` patterns 29. A closed window agrees with 108 of
  138.
- Exact timestamps, no frame counting. At 30,000/1,001 frames per second, 30 frames last
  1.001 s. Seven runs spanning 30 frames pass and seven spanning 29 frames (0.9676 s) fail.
- A pixel's last direction expires after the counting window (step 2). A transition one second
  or more after the pixel's last one starts a run whatever its direction, so a rise long after a
  rise counts like the first rise of a pixel that never changed. No text gives a limit, and with
  it no result on Trace's media and no verdict on the real footage changes. A run of changes in
  one direction that are each less than a second apart stays one run, however long it goes on.

So a count depends on the two seconds before it and on nothing older: the second it counts, and
the second before each transition in it. A check of a time range reads that much before the
range, and the intervals the first transitions looked back over, and then reports the flash
failures the whole video has on the range's frames
([ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md)).

<a id="pacing-allowances-are-consequences"></a>

### Pacing allowances

ITU-R Guideline 1 accepts flashes whose leading edges are 360 ms or more apart at 50 Hz, or 334 ms
or more at 60 Hz. Ofcom paragraph 3.1.1 accepts leading edges 9 frames or more apart, read as 9
frames of the United Kingdom's 25 per second, which is ITU-R's 360 ms (step 1a). seizurecheck has
no separate test for these, so a pixel fails on its count alone. When the rises and the falls are
both far enough apart, that follows from the count: any seven consecutive transitions hold two
edges of the same kind three flashes apart, and with leading edges at least 334 ms apart those
two are at least 1.002 s apart, so such a sequence never has seven runs within one second. When
only one direction is far enough apart, seven runs can fall within one second and the pixel
fails. A leading edge can be a rise or a fall, so the lenient reading accepts a pixel whose runs
in either direction are each far enough apart. The analysis evaluates it at 334 ms for ITU-R and
360 ms for Ofcom, measured on the frames' times
([ADR 0449](../adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md)).

With the rises and the falls both this far apart:

| Frame rate | Leading edges this far apart fail | One frame more passes |
| --- | --- | --- |
| 25 | 8 frames (320.0 ms) | 9 frames (360.0 ms) |
| 30 | 9 frames (300.0 ms) | 10 frames (333.3 ms) |
| 30,000/1,001 | 9 frames (300.3 ms) | 10 frames (333.7 ms) |
| 50 | 16 frames (320.0 ms) | 17 frames (340.0 ms) |
| 60 | 19 frames (316.7 ms) | 20 frames (333.3 ms) |

### Fast flashes

Decision record: [ADR 0047](../adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md).

ISO 9241-391 5.2.1 limits flashes to more than 3 and fewer than 65 in one second. The Trace
proposal merges flashes whose same-direction transitions are 15 ms or less apart into two
transitions. seizurecheck implements both with the `merge` interval in the pseudocode above: 1/65 s
for ISO, 15 ms for the Trace proposal, none for the other rule sets, whose texts have no upper
limit. A run that starts within the interval after the previous run of the same direction does not
add a run. It refreshes the earlier one, so a burst of fast flashes counts as two transitions for
as long as it lasts and for one second after.

ISO also checks a plain count for luminance and red flashes
([ADR 0456](../adr/0456-iso-counts-short-bursts-and-merges-fast-flashes.md)). Count pixels with seven through 129 runs in
the rolling second. Compare their area and the area after merging separately with the
quarter-frame limit. Either can fail on its own. Never add the areas.

At 120 frames per second, frames in the same direction are at least 16.7 ms apart and
neither rule set merges. At 130 frames per second, alternating frames merge under ISO.
At 144 they merge under both rule sets. ISO still fails at the onset of full-frame
alternation, from the seventh change through the 129th. Two bursts of five flashes at
72 Hz also fail the plain count. The merge still matters when three slower flashes
precede a burst of 140 changes in one second. It counts eight runs where the plain
count exceeds the upper bound.

## Flash area

Two models exist. Five rule sets use the first. The Trace proposal uses the second.

### Pixels that each exceed the limit

Decision record: [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md).

At every frame, the **flash area** of a kind is the set of pixels whose count exceeds the limit.
A rule set fails at that frame when the flash area is larger than its area limit:

```text
whole frame:    4 * pixels(flash area) > width * height
window w x h:   some position (x0, y0) has 4 * pixels(flash area inside the window) > F
```

`F` is the pixels of the 10 degree field that the `w x h` window holds, rounded as the comparison
needs (ADR 0444, and Windows below).

The WCAG sampled count includes the whole counting second and the lookback of each admitted transition. A luminance excursion
from an extreme other than the preceding sample keeps the per-pixel reading. Otherwise WCAG
checks whether the source pictures split into two successive intervals whose RGB
changes each fit in a rectangle at or below the area limit. If so, even the span from each pixel’s
first change to its last gives too little concurrent area. Otherwise the per-pixel reading below
applies. [ADR 0282](../adr/0282-bound-wcag-area-for-sequential-bursts.md)

A pixel's transitions need not happen at the same time as its neighbours'. Two regions that flash
out of step add up, as long as each pixel saw more than six transitions in the last second. This
is Harding FPA's published model, which reports the number of transitions seen by the most active
quarter of the picture over the most recent second (step 1c), and Trace's interference sets expect
it (step 1b):

- `broadcast_30fps_inf01/f002c015_f001cs012` has a target and an interfering pattern that together
  make more than six large transitions in a second, but no pixel sees more than six. Trace expects
  a pass. A counter of frame-wide events fails it and agrees with 133 of 138.
- `broadcast_30fps_inf02/f002tc03_f004ics03` has a small overlap of target and interference where
  pixels do see more than six transitions, each of them in step with more than a quarter of the
  frame. The overlap itself is far below a quarter. Trace expects a pass. A model that counts a
  transition whenever enough of the frame moves with it fails this video and agrees with 134 of
  138.

WCAG's "contiguous" is not a connectivity test. Trace's WCAG area sets expect failures for a hollow
shape, two bars, a diffuse pattern and corner brackets, all counted by pixels inside one window.

Boundaries follow each text: ITU-R and Ofcom say "more than" a quarter, ISO 5.2.1 and NHK/JBA
rule 1 (2) set the same limit in their own words, and WCAG passes at "no more than" a quarter of
the field. Exactly 25% passes under all five. No Trace video sits
on the boundary: the smallest failing area is 25.19% of the frame and the largest passing one
24.81%.

### Flashes that move

Decision record: [ADR 0465](../adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md).

An object that flashes while it moves can give every pixel too few transitions. So each rule set also counts over the
whole frame, on the same luminance transitions, and in a count of its own on the sampled red transitions of each red test
([ADR 0601](../adr/0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md)):

- The transitions of a frame in one direction are one change, and so is each connected part of them, on cells of 8 by 8
  pixels that hold how many of their pixels change. A small frame gets smaller cells. A change counts when it is over the area limit on its own and at most
  half as many pixels change the other way at the same time.
- A change goes on from an opposite one within the last second when more than half of each lies in the other, in the same
  place or shifted by the way the object moved while it was last shown.
- The edge of something that moves under steady light does not count. It is the last change in its direction moved on to
  the place right beside it, with nothing changing back in the last one's place since.
- More changes in a row than the transition limit break the rule. The area is the smallest in the row.
- Under NHK/JBA such a row of luminance changes can use the relaxed tier, as pixels can. It passes with the warning of the tier while it has at
  most ten changes, none of them too strong on more than a quarter of the frame, for no more than 2 seconds in a row and
  with no red transition within the second in the cells of its changes. A piece of a change that lies neither on the
  change before or after it nor in a cell beside it is left out of strength and red
  ([ADR 0600](../adr/0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md)).

A failure is left out where a failure of the count per pixel for flashes of the same kind covers it from its start to
its end.

### Synchronised transitions (Trace 2024)

Decision record: [ADR 0046](../adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md).

The Trace proposal counts a transition only when its summed area reaches the area threshold, where
areas add up when they transition in the same direction within 20 ms of each other.

```text
sync = 20 ms
at frame f, for each kind and each direction:
    S = pixels with a transition of that kind and direction dated within sync of t[f]
    a pixel of S with a transition dated at f is admitted when some w x h window that contains
    it has 4 * pixels(S inside the window) >= F
only admitted transitions reach the counting stage
the rule set fails at f when any pixel has count > limit
```

Below 50 frames per second, frames are more than 20 ms apart and `S` holds one frame's
transitions. At 50 and above, `S` spans neighbouring frames, so the admission of frame `f` is
decided once the frames within 20 ms after it have arrived, or the video has ended. A failure is
still reported at the frame's own position and time. A transition is dated at the frames in which
its pixel changes (ADR 0071), so an area that changed 33 ms before another is not in step with it
at any frame rate.

Evidence (step 1b): `trace24_30fps_sync01` pairs two sub-areas that together reach the threshold.
In step they fail. With one transition one frame late (33 ms) the video passes. The per-pixel
count without the gate agrees with 170 of 176 Trace expectations, the gate with 172. Counting
frame-wide events instead of per pixel agrees with 169.

No Trace video has a small area that sees more than six admitted transitions from two different
large areas. Under the pixel model of the other rule sets such a video passes. Under the Trace
rule set it fails, because the proposal's text asks only that each counted transition is large.
This is the stricter reading and is listed under
[tests seizurecheck must generate](#tests-seizurecheck-must-generate).

### Windows

Decision records: [ADR 0049](../adr/0049-flash-area-windows-scale-with-the-frame.md),
[ADR 0444](../adr/0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md).

| Rule set | Region | Area limit |
| --- | --- | --- |
| ITU-R, Ofcom, ISO, NHK/JBA | whole frame | more than 25% |
| WCAG 2.2 | any 341 x 256 window, scaled | more than 25% of the field the window holds |
| Trace 2024 | any 416 x 416 window, scaled | 25% of the field the window holds or more |

- The whole frame is analysed. No overscan border is trimmed
  ([ADR 0036](../adr/0036-analyse-the-whole-frame.md)).
- Scaling. Without user input the viewing condition is the video shown as large as it fits on a
  1920 x 1080 CSS-pixel display ([ADR
  0021](../adr/0021-viewing-condition-default-with-override.md)). With `k = max(width / 1920, height
  / 1080)` the WCAG field is `341 * k` by `256 * k` pixels and the Trace field `416 * k` square.
  A 1920 x 1080 file gets 341 x 256 (25% is 21,824 pixels), a 3840 x 2160 file 682 x 512.
- Field and window. A field rarely covers whole pixels: a 1280 x 720 file gets a WCAG field of
  227.33 x 170.67. The window is the field's width and height rounded up, at least 1, so it holds
  every pixel the field reaches into, and a window at every position counts whole pixels. The
  limit stays a share of the field's own area, kept as an exact fraction and rounded to whole pixels:
  down for WCAG's "more than" and up for Trace's "or more", so that a count of whole pixels
  breaks it exactly when it breaks the limit on the exact area. At 1280 x 720 the WCAG window is
  228 x 171 and more than a quarter of the field's 38,798 pixels starts at 9,700. The flash area
  under a field is largest where its edges lie on pixel edges, where a window holds the whole
  field, so no placement of the field that breaks the limit passes. A flash spread to the
  window's edges can fail a little early, by up to one partial row and column
  ([ADR 0444](../adr/0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md)).
- A size shown at, `--shown-at WxHpx`, replaces the 1920 x 1080 display by the CSS size at which
  a web page draws the file's picture, each direction on its own: the WCAG field is
  `341 * width / W` by `256 * height / H` and the Trace field `416 * width / W` by
  `416 * height / H`, which is the page's block on a picture it stretches to W x H
  ([ADR 0370](../adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md)). A 1920 x
  1080 file shown at 2560 x 1440 gets a field of 255.75 x 192 in a window of 256 x 192 (a quarter
  is 12,276 pixels), a 300 x 200 file shown at 300 x 200 gets 341 x 256, larger than the frame,
  and shown at 600 x 200 gets 170.5 x 256 in a window of 171 x 256.
- A stated viewing condition replaces the window by each rule set's field at that screen size
  and distance. For the Trace proposal it is a square with the pixel area of a 10 degree circle,
  which is how the proposal derives 416 from 0.0213 degrees per CSS pixel (step 1a). For WCAG it
  is the rectangle that technique G176 gives for a known display, 10 degrees wide and 7.5 high
  (step 1a, [ADR
  0367](../adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md)).
  If the window is larger than the frame, it is clipped to the frame and the limit stays a
  quarter of the unclipped field. The same holds for a default window on a frame that is
  narrower or lower than it.
- A stated range of distances gives every such field twice, from its nearest and from its farthest
  distance, and a frame fails when it fails in any window. Each window takes its angles from its
  own distance ([ADR 0590](../adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md)).
- The stated values are the width and height of the screen's picture area, or its diagonal, and
  the viewing distance, each in whole micrometres
  ([ADR 0070](../adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md),
  [ADR 0369](../adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md)). A diagonal
  gives the picture of the frame's own shape, each side rounded up to a micrometre. The video
  fills the picture as far as its shape allows, so a millimetre holds
  `s = max(width / picture width, height / picture height)` pixels. Seen head-on from the distance
  `d`, the Trace square is `sqrt(pi) * tan(5 degrees) * d * s` pixels a side, and the WCAG
  rectangle `0.1745 * d * s` by `0.1309 * d * s`, G176's factors, each field in a window rounded
  up as above. A screen of 509 by 286 mm seen from 711 mm gives fields of 416.3 by 416.3 and
  468.5 by 351.5 pixels on a 1920 x 1080 frame, in windows of 417 by 417 and 469 by 352.
- The 416 x 416 window belongs to the Trace 2024 rule set only (ADR 0017). It is the proposal's
  limit for a screen of unknown type and size, and Trace's own lists expect it (step 1b). A stated
  viewing condition selects the proposal's limit for a known screen. The proposal's limit of 25%
  of the screen for a television is not applied, because a file does not say where it is shown.

Every window position is evaluated exactly with an integral image:

```text
I[y][x] = number of flash-area pixels in rows < y and columns < x       # (H+1) x (W+1), 32 bit
sum(x0, y0) = I[y0+h][x0+w] - I[y0][x0+w] - I[y0+h][x0] + I[y0][x0]
fails = some x0 in 0..=W-w and y0 in 0..=H-h has 4 * sum(x0, y0) > F
```

If the whole flash area is not larger than the limit, no window can be, and the integral image is
skipped. The Trace gate uses the same sums: mark every window position that reaches the threshold,
build a second integral image over the marks, and admit a pixel when any marked position among the
`w x h` positions whose window contains it is set.

Worked example, WCAG on 1920 x 1080: Trace's mask `f002_on_341x256` has 22,400 pixels, all inside
one window: `4 * 22,400 = 89,600 > 87,296`, fail. Mask `a002_on_341x256` has 20,800:
`83,200 <= 87,296`, pass.

## Red flashes

Decision record: [ADR
0048](../adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md). The definition
itself, saturated red with a red share of at least 0.8 and a chromaticity change on the CIE 1976
diagram, is martinfrancois's decision for ITU-R, Ofcom and NHK/JBA, whose texts give no number ([ADR
0016](../adr/0016-iso-red-flash-definition-for-broadcast-standards.md)).

```text
function red_transition(samples, k):
    if code values[k] == code values[k-1]:
        return none                                  # the pixel did not change at k, ADR 0071
    for j = k-1 down to oldest_sample(k):            # as for a luminance transition
        if red[j] != red[k] and far(j, k):           # red[] under one red test, ADR 0334
            return INTO_RED if red[k] else OUT_OF_RED
    return none

far(j, k), with du = u[k] - u[j] and dv = v[k] - v[j]:
    black[j] or black[k], or
    25 * (du * du + dv * dv) >  65,536 * 65,536     # more than 0.2: ISO, WCAG, ITU-R, Ofcom, NHK/JBA
    25 * (du * du + dv * dv) >= 65,536 * 65,536     # 0.2 or more: Trace 2024
```

- Red share on linear values. Trace's lists only come out with the share taken after the
  transfer function: 137 of 138 broadcast expectations, against 117 with the share of the stored
  values. The WCAG definition says the same; ISO Annex E does not say
  ([ADR 0048](../adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)).
- In the content's own primaries or in BT.709 primaries. A colour is a saturated red when its
  share is 0.8 or more in either, so that light that is a saturated red in a BT.709 file is one
  in a wide-gamut file too, up to the rounding of the light and of the conversion. These are two red tests. Content in BT.709 and 525-line primaries
  has the own test alone, because the other finds no further red there. Content in 625-line, P3
  and BT.2020 primaries has both. WCAG defines the share on linear sRGB values, and ISO Annex E
  draws one region for PAL and HDTV and one for NTSC. The XYZ matrix uses the primaries of the
  colour description
  ([ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md)).
- The red rule is read under each test apart: a red transition has one colour that passes a
  test and one that fails the same test. Every reading, the comparison within 66 ms and each
  gradual one, runs once per test, with the flags and shares of that test and counts of its own.
  A frame fails when it fails under either test, joined as the two readings of luminance
  transitions are (ADR 0325). So every transition and every count of the own test stays as it
  was. Under NHK/JBA, a red transition under either test can also rule out the relaxed tier
  (ADR 0407). A red failure that both tests find reports the
  larger of the two areas, on a tie the first window in row order, and under the Trace proposal
  the focus of the test that fails first, or of the one that holds more pixels where both begin
  at one frame. The count timelines of such content come luminance, red, scene changes. The two
  readings of luminance transitions join as before, so content with one red test keeps its
  results. A failure that the second test alone finds rests on the interpretation
  `red-share-in-bt709-primaries`. Two colours that are saturated reds in BT.709 primaries only make no transition between
  them, which needs BT.2020 light outside the Display P3 gamut to be 0.2 apart (ADR 0334).
- Red and luminance count separately, each against the same count and area limits (WCAG,
  ISO 5.2.3 and the Trace proposal say so; for ITU-R and Ofcom, step 1b). A video fails when
  either count exceeds the limit. Merging both kinds into one sequence agrees with 131 of 138
  broadcast expectations and 166 of 176 Trace expectations, separate counting with 137 and 172.
- Each rule set keeps its own boundary (ADR 0017): ISO and WCAG say more than 0.2, the Trace
  proposal 0.2 or greater. No Trace video sits on the boundary: the nearest distances are 0.1955
  and 0.2017.
- Black has no chromaticity, and a change between a saturated red and black counts. No step of
  the procedure answers this: the texts do not mention it and no Trace definition holds such a
  change, so the stricter reading applies. The other reading gives black the white point's
  chromaticity. Then the red primary (255, 0, 0) is 0.259 from black and counts, while a weaker
  saturated red such as (139, 50, 50) is 0.149 away, changes luminance by 16 cd/m2 and would pass
  every rule set as a full-frame flash against black. A dark grey such as (1, 1, 1) does have
  the white point's chromaticity, so the rule has a step at black. That step belongs to the open
  point on very dark pixels.
- Sampled red transitions use the same earlier samples, the same runs, the same window and the same
  area models as luminance transitions. The proposal words its qualifying duration for "a slow
  change in luminance or color", so a red change over two frames at 30 frames per second counts
  ([ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)): under WCAG the fine pattern test drops red transitions like
  luminance transitions, and under the Trace proposal a red transition goes through the
  synchrony gate with the red transitions of its direction. The two kinds never add up to one
  area.
- WCAG also counts coarse regions undergoing synchronous red excursions along one RGB axis.
  The same pixels must qualify on successive dates in the counting second. A region in the
  opposite phase can contribute concurrent area.
- WCAG counts in the same way coarse regions whose pixels change together between turning
  points of their red share R/(R + G + B). Each pixel keeps the extreme of the share since its
  last red transition and the colour farthest back from that extreme since. A later colour on
  the other side of the saturated-red test and more than 0.2 from the extreme is a red
  transition, with no limit of time, and makes the extreme the turning point it is measured
  from. A colour that is a red transition from the colour farthest back and not from the
  extreme starts the pixel's sequence again. This is the reading with breaks. A second count, the
  unbroken reading, has no such restart and measures from the extreme alone. The sampled count
  and these three counts remain independent, and a frame reports the largest.
  [ADR 0280](../adr/0280-count-synchronized-single-channel-red-excursions.md),
  [ADR 0291](../adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md),
  [ADR 0500](../adr/0500-red-transitions-are-counted-a-second-time-without-starting-again.md)
- A red transition is dated at the frames in which the pixel's code values change, as a
  luminance transition is dated at the frames in which the luminance changes
  ([ADR 0071](../adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md)).
  Without that, a pixel that turned red would still count as changing for as long as the far
  colour is among the earlier samples, and the gate would add it to an area that changes later.

Worked example: (139, 50, 50) is a saturated red (share 0.8019). Against (60, 132, 132) the
distance is 0.1955, no red transition. (101, 34, 34), share 0.8027, against (9, 63, 63) is 0.2058
apart, a red transition. (100, 34, 34) has a share of 0.7993 and is not a saturated red.

## Rule sets

Each rule set below is data: the code holds one constant per row, with the clause in its comment.

### ITU-R BT.1702-3

| Item | Value | Clause |
| --- | --- | --- |
| Critical difference, darker state below 160 cd/m2 | 20 cd/m2 or more | Annex 1, Guideline 1 |
| Critical difference, darker state 160 cd/m2 or above, PQ and HLG content | Michelson contrast above 1/17: `17 * (hi - lo) > hi + lo` | Annex 1, Guideline 1 |
| Critical difference, darker state 160 cd/m2 or above, SDR content | none: no transition exists | Annex 1, Guideline 1 |
| Count | more than 6 transitions (three flashes) within any one second | Annex 1, Guideline 1 |
| Area | more than 25% of the frame | Annex 1, Guideline 1 |
| Red | transition to or from a saturated red, no number in the text | Annex 1, Guideline 1; martinfrancois's decision on the definition |
| Screen | SDR white 200 cd/m2, HLG 1,000, PQ per code value | Annex 1 note 3, Annex 2 Table 1 |
| Longer than five seconds | warning only | Annex 1, Guideline 1, last paragraph |

Annex 2 Figure 3 note 2 says "1/17 or more" where Guideline 1 says "more than 1/17". Guideline 1
is the rule and decides
([ADR 0052](../adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md)). On HDR content
the two differ at exactly 1/17 with the darker image at 160 cd/m2 or above, and just above 160 cd/m2,
where the note starts its contrast rule at 161.7 cd/m2 for PQ and 160.7 for HLG. On SDR content they differ over the whole band above
160 cd/m2: the note gives SDR the contrast rule too, from 160.4 cd/m2 on, while Guideline 1 applies
it to HDR programmes only. So SDR content has no transition between two images that are both at
160 cd/m2 or more.

### Ofcom Guidance Notes, Section 2, Annex 1

| Item | Value | Clause |
| --- | --- | --- |
| Critical difference | 20 cd/m2 or more, darker state below 160 cd/m2 | paragraph 3 |
| Critical difference, darker state 160 cd/m2 or above, PQ and HLG content | Michelson contrast above 1/17, the limit of ITU-R BT.1702-3 | none in the text; [ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md) |
| Count | more than 6 transitions within any one second | paragraph 3.1.1 |
| Area | more than one quarter of the frame | paragraph 3.1.1 |
| Red | transition to or from a saturated red | paragraph 3; martinfrancois's decision on the definition |
| Screen | gamma 2.2 table, peak white 200 cd/m2 | footnotes 1 and 2, voltage table |
| Longer than five seconds | warning only | paragraph 2 |

### ISO 9241-391:2016

| Item | Value | Clause |
| --- | --- | --- |
| Critical difference | 20 cd/m2 or more, darker state below 160 cd/m2 | 5.2.1 a) |
| Critical difference, darker state 160 cd/m2 or above, PQ and HLG content | Michelson contrast above 1/17, the limit of ITU-R BT.1702-3 | none in the text; [ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md) |
| Area | more than one quarter of the frame | 5.2.1 b) |
| Count | 7 to 129 runs in one second, or at least 7 after merging | 5.2.1 c) |
| Red | saturated red (share at least 0.8) against a colour more than 0.2 away | 5.2.3, Annex E |
| Longer than five seconds | warning only | 5.2.4 |

### WCAG 2.2 Success Criterion 2.3.1

| Item | Value | Source in WCAG 2.2 |
| --- | --- | --- |
| Critical difference | 10% or more of the maximum relative luminance, darker state below 0.80 | definition of general flash and red flash thresholds |
| Critical difference, HDR, darker state 160 cd/m2 or above | Michelson contrast 1/17 or more | Understanding 2.3.1 |
| Count | more than 6 transitions within any one second, luminance and red each | definition, note 2 |
| Area | more than 25% of any 10 degree field, 341 x 256 CSS pixels | definition, note 1 |
| Red | saturated red (share at least 0.8) and more than 0.2 on the u'v' diagram | definition, note 3 |
| Exemption | fine, balanced patterns | definition, exception |

For sRGB content, 10% and 0.80 of the maximum are 20 and 160 cd/m2 on the 200 cd/m2 scale, so
WCAG finds the same transitions as ITU-R, Ofcom and ISO.

### Trace Center 2024 proposal

| Item | Value | Section of the proposal |
| --- | --- | --- |
| Critical difference, lower state below 80% of reference | 10% of reference or more | luminance transition |
| Critical difference, lower state at 80% or above | Michelson contrast 1/17 or more | luminance transition |
| Time limit | 66 ms to reach the critical difference | qualifying transition duration |
| Count | more than 6 transition counts in any one second, luminance and red each | main criterion |
| Synchrony | same direction within 20 ms | sufficiently synchronized |
| Area | 25% or more of any 416 x 416 CSS-pixel window | potentially hazardous area threshold |
| Fast flashes | same-direction transitions 15 ms or less apart merge | fast flashes |
| Red | saturated red against a colour 0.2 or more away | red transition |

The reference is relative luminance 1.0 for sRGB and 200 cd/m2 for video, also for PQ and HLG.

### NHK/JBA guideline, revision of 1 April 2020

Decision records: [ADR
0050](../adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) for the
readings, [ADR
0086](../adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md) for how the
relaxed tier is measured, and [ADR
0087](../adr/0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)
for what a result reports. Both columns are in the code. No published test media exist for this
guideline, so `crates/seizurecheck-core/tests/flash/nhk_jba/` holds a test on both sides of every
limit.

| Item | SDR content | HDR content (PQ, HLG) | Clause |
| --- | --- | --- | --- |
| Critical difference | 20 cd/m2 or more | darker below 160: 20 cd/m2 or more; else more than 1/8 of the darker state: `8 * (hi - lo) > lo` | rule 1 (2) |
| Count | more than 6 transitions (3 flashes) in one second | same | rule 1 |
| Area | more than one quarter of the frame | same | rule 1 (2) |
| Relaxed tier: eligibility | no red transition on a pixel in the luminance flash area in the same second | same | rule 1 (1) and (3), ADR 0407 |
| Relaxed tier: count | up to 10 transitions (5 flashes) in one second | same | rule 1 (3) |
| Relaxed tier: strength | no more than a quarter of the frame with transitions above 40 cd/m2 | same area, with 40 cd/m2 when the darker state is below 160 and 1/4 of the darker state otherwise | rule 1 (3) |
| Relaxed tier: duration | at most 2 s | same | rule 1 (3) |
| Red | no relaxed tier | same | rule 1 (1); martinfrancois's decision |
| Scene change | more than 40 cd/m2 | darker below 160: more than 40 cd/m2; else more than 1/4 of the darker state | rule 2 |
| Scene change count | more than 3 in one second | same | rule 2 |
| Screen | 200 cd/m2 | HLG 1,000, PQ 10,000 | note 1 |

- "10 percent" and "20 percent" are 20 and 40 cd/m2. The guideline does not say what the
  percentages are shares of. Its own HDR reading replaces 10% by 20 cd/m2 and 20% by 40 cd/m2,
  and note 1 sets the SDR peak to 200 cd/m2, of which they are 10% and 20%. Harding FPA reads 20%
  as 20 IRE of the signal. The guideline's own numbers come first (ADR 0008).
- SDR has no darker-state condition. The SDR text states none. The HDR reading adds one.
- The reading for HDR content applies to content with a PQ or HLG transfer function and a pixel
  above 200 cd/m2 in some frame analysed. The text says content with regions above 200 cd/m2,
  and an SDR signal can't exceed its 200 cd/m2 peak. PQ and HLG content that stays at or below
  200 cd/m2 gets the SDR column. The analysis learns the brightest pixel only at the end, so it
  measures such content with both columns and keeps the one the brightest pixel picks
  ([ADR 0211](../adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md)).
- Rule 1 verdict. With `A(n)` the share of the frame whose pixels count `n` or more runs of
  luminance transitions in the last second:

  ```text
  if the red flash area > 1/4: fail for red flashes under rule 1 (1)
  if A(7) > 1/4: check each limit of rule 1 (3) for luminance
      if a pixel in A(7) has a red transition in this second: fail at the three-flash limit
      if A(11) > 1/4: fail for more than 5 flashes in a second
      if strong area > 1/4: fail for strength
      if the use of the tier lasts more than 2 s: fail for duration
  when the use ends: warn once if no frame of that use failed rule 1 (3)
  ```

  A use lasts while `A(7)` stays above a quarter. A single red transition on a pixel in
  `A(7)` suffices, even if the red flash area is empty. Check each frame's own second for
  sampled and gradual red transitions under either red test. A transition outside `A(7)`
  leaves the tier unchanged. Neither case resets the duration
  ([ADR 0407](../adr/0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md)).

  For this check, keep the latest red transition date at each pixel separately from the
  flash counts. Use the detection frame for a sampled transition and the first frame of the
  change for a gradual one. Streaming analysis checks for overlap only when `A(7)` exceeds
  a quarter. Batched analysis checks for overlap while a tile still holds that frame's
  runs, then uses the result only if the whole frame's `A(7)` exceeds a quarter.

  The strong area counts pixels in `A(7)` with a run above the relaxed strength limit.
  A run's strength is the largest difference between the luminance before its first member and
  any member of the run. The luminance before the first member is the earlier sample that the
  member is measured against. A strong run counts while its first member is
  inside the second. The first transition of the first second is the oldest run inside it that
  the rings of the flash area hold, and the first frame of that second where a ring is full of
  its runs. The latest transition is the latest frame at which a pixel of the flash area started
  a run. The duration runs between those first and latest transitions (ADR 0086).
- Rule 2, scene changes. A scene change is a frame where at least 80% of the pixels have a
  transition above the scene-change strength, in either direction. It has a direction when the
  pixels that go that way are at least 80% of the frame by themselves. Otherwise it is an
  inversion: parts of the picture brighten while others darken. Scene changes are counted like
  transitions: runs of the same direction count once, and more than 3 runs within one second
  fail. An inversion continues no run and none continues it, so each one counts
  ([ADR 0338](../adr/0338-a-scene-change-continues-the-one-before-only-in-one-direction.md)).
  An inversion can take longer than the 66 ms of a scene change. Where at least 80% of the pixels
  pass the strength at one frame, each measured from its last turning point, the frame holds a slow
  change of the picture. The change goes on while at least 80% of the frame goes the same way pixel
  by pixel. It is an inversion, and counts with the scene changes, when at least 80% go the other way
  than in the change before and neither direction is 80%. The change it undoes counts too, unless one
  direction is 80% of it. Slow changes in one direction and slow changes to a new picture don't count
  ([ADR 0530](../adr/0530-an-inversion-counts-however-long-it-takes.md)).
  The 80% is Harding FPA's published reading
  (step 1c). Trace's experimental set `scene_30fps_0p1rl` expects the same logic with a 0.1
  threshold: the event model agrees with 12 of 12, the pixel model of rule 1 with 10 of 12, and
  counting without alternation with 9 of 12. A test runs the set with that threshold in place of
  the guideline's. With the guideline's 40 cd/m2 no video of the set has more than two scene
  changes, so the set says nothing about that number. The strength of a pixel's transition is
  its change from the earlier sample that it is measured against.

### Boundaries as encoded

Each wording below was checked in the published text itself. A boundary test for each row sits
at the limit and on both sides of it. `lo` and `hi` are the darker and brighter luminance, `dist2`
the squared chromaticity distance as an exact fraction.

| Rule set | Wording | Encoded as |
| --- | --- | --- |
| ITU-R BT.1702-3, Guideline 1 | darker image "below 160 cd/m2", change "of 20 cd/m2 or more" | `lo < 160` and `hi - lo >= 20` |
| ITU-R BT.1702-3, Guideline 1 | HDR, darker image "not less than 160 cd/m2", "more than 1/17" | `lo >= 160` and `17 * (hi - lo) > hi + lo` |
| ITU-R BT.1702-3, Guideline 1 | "more than 25%", "more than three flashes" | `4 * area > total`, more than 6 runs |
| Ofcom Annex 1, paragraphs 3 and 3.1.1 | 20 cd/m2 "or more", darker "below 160", "more than one quarter", "more than three" | the same forms |
| ISO 9241-391, 5.2.1 and 5.2.3 | at least 20 cd/m2, darker below 160, more than a quarter, more than 3 and fewer than 65, more than 0.2 | the same forms; `25 * dist2 > 1` |
| Ofcom and ISO 9241-391, no wording of their own | HDR, darker state at 160 cd/m2 or more: ITU-R's "more than 1/17" ([ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md)) | `lo >= 160` and `17 * (hi - lo) > hi + lo` |
| WCAG 2.2, 2.3.1 | "10% or more", darker "below 0.80", "no more than" 25% passes, "more than 0.2" | `>=`, `<`, fail on `>`, `>` |
| WCAG 2.2, Understanding 2.3.1 | HDR: Michelson contrast "1/17 or greater" | `17 * (hi - lo) >= hi + lo` |
| Trace 2024 proposal | 1/17 "or greater", area "equals or exceeds", red "0.2 or greater" | `>=` in all three |
| NHK/JBA | area over 1/4, change of 10% or more, over 1/8 and over 1/4 of the darker state, over 20% for scene changes | `>`, `>=`, `>`, `>`, `>` |

## Extended flashing

Decision records: [ADR 0035](../adr/0035-extended-flashing-is-a-warning.md) for the warning,
[ADR 0051](../adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md),
[ADR 0448](../adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md) and
[ADR 0472](../adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md)
for the measure, and
[ADR 0149](../adr/0149-extended-flashing-is-timed-on-whole-frames.md) for its timing.

ITU-R, Ofcom and ISO 5.2.4 say that flashing for more than five seconds may be a risk even when it
meets the limits, and give no rule. seizurecheck reports it as a warning under those three rule sets.
A warning never changes a verdict.

Harding FPA and PEAT publish the span: activity near the limit in at least 80% of five seconds.
Only IRIS publishes a level in transitions: 4 to 6 in the last second (step 1c). Each kind of
flash, luminance and red, is near the limit on its own at frame `f` when either holds:

- `W(f) >= 4`, with `W(f)` the largest `n` such that the pixels with `n` or more runs of that kind
  in the last second exceed the rule set's area limit. Four runs are two flashes in a second, two
  thirds of the limit.
- The pixels with more than six runs of that kind, over the count limit, cover more than 1.5% of
  the frame. Harding FPA warns on flashing over the count limit on less than a quarter of the
  screen, and PEAT 1.6 warned on a box of 1.99% of the frame and not on one of 1.04%.

seizurecheck warns when the frames near the limit of one kind fill at least 80% of the time of any
five-second span. The warnings of the two kinds whose frames overlap or touch are one warning, and
its area is the largest count of pixels with four or more runs among its frames.

A frame near the limit lasts until the next frame begins, and the last frame until the end the
file states, or as long as the time between the last two where it states none, or after a time
range until the end of the margin after it
([ADR 0214](../adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md)). A span is the five
seconds that end where a frame begins or the last frame
ends, and a video shorter than five seconds has none. Spans whose frames near the limit overlap or
touch make one warning, from its first such frame to its last, with the largest flash area among
them. A time range reads the span before it, so that every span that ends in the range is judged. A
span that ends after the range is not, so a range that ends inside such flashing can miss its
warning.

## Large flashes within the area limit

Decision record: [ADR 0533](../adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md).

A quarter of the frame covers more of the view on a large or close screen than on the television it
was chosen for. A rule set that measures the whole frame warns when the pixels with more runs than its
count limit are within its area limit and `area / distance^2` is over 0.006 sr. Area and distance are
those of the viewing condition, by default 3 picture heights, and the nearest distance of a range. The
comparison is made once, as the
largest whole number of pixels that is not over it. Frames in a row make one warning, which goes when
it overlaps or touches a flash failure or a warning of the relaxed tier. The rest are joined when at
most a second apart with no such failure or warning between them.

## Possible flashes on moving objects

Decision record: [ADR 0463](../adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md).

An object that flashes while it moves can leave every pixel within the limit, and one that jumps can
escape the [count of flashes that move](#flashes-that-move) too. Beside both counts, seizurecheck measures the lit area `L(f)`: the pixels that turned
up less those that turned down, since the first frame. A pixel turns when its luminance is the
critical difference away from its lowest or highest since it last turned. Movement lights as many
pixels as it darkens, so it leaves `L` as it is, and a flash changes it wherever the object is.

A swing is a rise or a fall of `L` by more than an area `A`, up and down in turn. `A` is the area
limit of a rule set that measures the whole frame. Under WCAG and the Trace proposal it is a tenth
of the frame, or their own limit where that is larger. At a frame with more swings in the last
second than the transition limit, seizurecheck warns of a possible flash on a moving object, unless
the pixels with as many turns of their own are over `A`: then the run count has seen the flashes. A
warning that begins and ends within a second of a luminance flash failure of the rule set, or of its
warning of the relaxed tier, is dropped. The warning never changes a verdict.

`L` is measured on one pixel in each cell of a grid, at least 2,048 for a frame that has as many,
straight from the decoded frame. The stage keeps for each sample its lowest and highest luminance,
its direction and the frames of its last seven turns. `flash/moving.rs` holds it.

## Fine balanced patterns under WCAG

Decision record: [ADR 0055](../adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md).

WCAG exempts flashing that is a fine, balanced pattern, such as white noise or a checkerboard with
squares smaller than 0.1 degree. A 10 degree field is 341 pixels wide in WCAG's own estimate, so
0.1 degree is 3.41 pixels at 1920 x 1080.

Under a stated viewing condition 0.1 degree is a hundredth of the width of G176's rectangle,
`0.001745` times the viewing distance (ADR 0367), and `3.41 * k` and `6.82 * k` below are that
length and twice that length in pixels.

seizurecheck drops a transition from the WCAG flash area when it is fine and balanced. Two tests
decide, for a pixel with a transition at frame `f`:

```text
m = ceil(3.41 * k)             # smallest square that is not smaller than 0.1 degree; 4 at k = 1
b = max(2, floor(6.82 * k))    # balance box of 0.2 degree; 6 at k = 1

coarse   = some m x m block that contains the pixel has a transition in the same direction
           at f in every one of its pixels
up, down = pixels with a rising and a falling transition at f in the box of columns
           x - floor(b / 2) .. x - floor(b / 2) + b - 1 and the same rows around y,
           clipped to the frame
dropped  = not coarse and 4 * |up - down| <= up + down
```

The block test is WCAG's size: a square of 0.1 degree or more always holds an `m` x `m` block, a
smaller square never does. The balance test keeps fine detail that flashes in one direction, such
as thin lines. A uniformly flashing area has `down = 0` and is never dropped, also at its edge, so
Trace's WCAG area sets are unaffected.

A prototype, which is not in the repository, on synthetic frames at `k = 1`, in which every pixel
has a transition: checkerboards with squares of 1, 2 and 3 pixels lose every transition, squares of
4 to 8 pixels keep every one, and white noise keeps about 14%. Today
`checkerboards_with_squares_of_1_to_3_pixels_do_not_count_under_wcag` and
`checkerboards_with_squares_of_4_and_5_pixels_count_in_full` in
`crates/seizurecheck-core/tests/flash/fine_patterns.rs` hold the checkerboards; no test holds the
share of white noise. The balance test alone would also drop squares of 4 pixels, which
is why the block test exists. The limit of 1/4 has no published source. It is the
strictest limit that passes white noise at 1280 x 720 and 1920 x 1080. One harmless clip of the
reference set fails at 1/8 and passes at 1/6.

The balance box shrinks with the frame. At 16:9 it holds 25 pixels from 792 to 950 lines, 16 from
634 to 791, 9 from 476 to 633 and 4 from 317 to 475. A smaller box is out of balance by chance more
often, apart from small jumps, because the imbalance moves in steps. So white noise of single black
and white pixels fails WCAG at 317 to 633 lines when every pixel swaps at once or the noise is new in
each frame. When every pixel swaps, it also fails at about 792 to 950 lines, just over the limit.
WCAG exempts such noise, so these are false alarms
([issue 1026](https://github.com/martinfrancois/seizurecheck/issues/1026)). With fewer lines a pixel is larger than 0.1 degree, and noise fails as the text asks.

The test runs after detection and before counting, on the transitions of one frame. It is the
admission rule of the WCAG detector, so the WCAG rule set keeps its own counts.

## Balanced transitions of a failure

Decision record:
[ADR 0158](../adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md).

Motion stays in the flash count (ADR 0140, ADR 0156, ADR 0178). Step 4 of ADR 0015 asks the
report to say where that reading may affect a verdict, so each failure for luminance flashes
carries how many of its transitions balance. That is a measurement next to the flash area. It
changes no verdict, failure, area, count or warning.

```text
s     = floor(128 * max(width / 1920, height / 1080)), at least 1   # the side of a box
over  = pixels with more runs in the counting window than the flash limit allows,
        on the whole frame and before any window
up, down (box, f) = pixels of over with a rising, a falling admitted transition at f,
        in the box of s x s on the grid from the top left corner of the frame
balanced (box, f) = 4 * |up - down| <= up + down

transitions (failure) = sum over its frames and all boxes of up + down
balanced (failure)    = the same sum over the boxes that balance
none                  when transitions < s * s
named                 when 8 * balanced >= transitions
```

A failure that is named lists `motion-counts-as-flashing`, and its rule set's result lists it
then. The failure does not rest on it: whether the video would pass without motion is not known.

The counting stage measures the numbers on the bands of rows of the flash area. Each band counts
its boxes, the counts of all bands are added per box in the order of the bands, and only then is
a box held against the balance limit, so the numbers are the same on any number of threads. Rule
sets that share a stage share the numbers. Under the NHK/JBA relaxed tier each tier limit gets the
numbers of the pixels over the flash limit. A failure adds up the numbers of its frames, and the
floor applies once it has all of them. Failures for red flashes and for scene changes carry none.

## Numbers and determinism

Decision record: [ADR
0053](../adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md).

A verdict must be identical on x86-64 and ARM64 and on Linux, macOS and Windows.

- Everything after the lookup tables is integer arithmetic. Luminance, chromaticity, the red
  test, critical differences, counts, areas and time comparisons use the forms shown on this page.
  Ratios are compared by cross-multiplication in 64 bits: `17 * (hi - lo) > hi + lo`,
  `4 * area > total`. The squared red distance `25 * dist2 > 1` is cross-multiplied in 256 bits.
- Lookup tables are the only place with floating-point arithmetic. A table is built at first use from
  the transfer function with the `libm` crate's functions in 64-bit floats and rounded half up to
  an integer. A test pins the SHA3-256 digest of every table, so a platform that builds a
  different table fails the tests.
- On x86-64 the lowest and the highest luminance of 16 pixels are found with an instruction that
  compares floats, because the older processors have none for 32-bit integers. The luminances, with a
  constant added, are read as the bits of positive floats, which have the same order. Nothing is
  calculated or rounded, and the constant is taken off again
  ([ADR 0681](../adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md)).
- Luminance resolution. One unit is 1/65,536 cd/m2. The closest that any Trace definition
  comes to a luminance limit is 0.036 cd/m2 (19.964 against 20), about 2,300 units. The closest
  red share is 0.79986 against 0.8, and the closest chromaticity distance 0.2017 against 0.2.
- Time is the frame's presentation timestamp times the stream's time base, kept as integers.
  `t[k] - t[j] < 1 s` is `(pts[k] - pts[j]) * tb_num < tb_den`.
  A container with a coarse time base rounds frame times: Matroska's usual 1 ms makes two frames
  at 30 frames per second 66 ms apart in some places and 67 ms in others, which would move
  frames in and out of the 66 ms. The decoder must hand over exact frame times for a stream
  with a constant frame rate. The test list holds such a file.
- Areas are pixel counts. Integral images hold 32-bit counts, enough for 8K frames. A frame of
  2^32 pixels or more is refused when a selected rule set measures windows.
- Parallel work can't change a result. Photometry, detection and counting are independent per
  pixel and can run on horizontal bands. Bands return integer sums, maxima and flags that are
  combined in band order. No floating-point sum crosses a band, and no verdict path iterates a
  hash map. The conversion to R'G'B', photometry, transition detection, the run rings and the
  flash area of the whole frame run on bands of 16 rows on as many threads as the caller asks for
  ([ADR 0124](../adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md)). The integral images
  of admission and of the windows of the area stage are counted on the same bands, each band from
  0, and then carried down by what the bands above hold; the WCAG fine pattern test also tests its
  pixels on the bands
  ([ADR 0181](../adr/0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md)).
  The pattern detector's per-pixel steps after its frame map count each band's tiles and
  add them up in band order
  ([ADR 0182](../adr/0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md)).
  The rest of admission, the densest window and scene changes run on one thread.
  [Performance](../performance.md) holds the measured speed.

## Shape of the core

Decision record: [ADR 0054](../adr/0054-one-pass-core-with-rule-sets-as-data.md).

```text
Frame            width, height, timestamp (integer pts, rational time base),
                 planes (packed RGB or planar Y'CbCr with subsampling, 8 to 16 bit),
                 colour description (primaries, transfer, matrix, range), field order
RuleSet          id, edition, analysis version, clause references,
                 photometric model per content class, critical differences, lookback, limit,
                 merge interval, admission rule (all | fine pattern | synchrony gate),
                 area test (flash area | any pixel), region, comparison,
                 red boundary, scene-change rule, relaxed tier, warning rule, interpretations
Detector         photometric model + critical difference + lookback + merge interval +
                 admission rule;
                 owns per-pixel history and run rings; shared by rule sets with equal parameters
Analyzer         new(rule sets, viewing condition, first frame's description)
                 with_options(the same, plus time range, margins and threads)
                 push(frame) -> () or an error
                 finish() -> Analysis or an error
Analysis         per rule set: verdict, verdict under the lenient readings,
                 analysis version,
                 failures (clause, kind, start, end, count, area in pixels and as a share,
                           window position, limit, lenient outcome), warnings,
                 interpretations relied on,
                 plus the viewing condition and the colour description used
```

What the code has of this today, and where it differs:

- `Analyzer::new` takes the rule sets, the viewing condition and the format of the frames. The
  viewing condition is the default or a stated screen (ADR 0070). The result carries it, and per
  rule set the window it measured in, in pixels of the frame.
- `Analyzer::with_options` takes the time range, the margins read around it and the number of
  threads as well, so nothing about an analysis changes once it is set up (ADR 0580).
- The area test follows from the admission rule: a rule set with the synchrony gate applies its
  area limit to each transition and fails on any pixel over the count, every other rule set
  compares the flash area with its limit, on the whole frame or in every window.
- `push` refuses a frame of another format, another time base or a timestamp that does not rise,
  and leaves the analysis as it was. It also refuses the frame after frame 2^30 - 1, because a run
  stores its frame number in 30 bits (`AnalysisError::TooManyFrames`). `finish` refuses a video
  without frames, which gets no verdict.
- The detector is three kinds of stage: photometry per photometric model, detection per
  photometric model, lookback and critical difference or chromaticity distance, for red also per
  red test and per reading of a red transition, and counting per
  detection, transition limit, merge interval and admission rule. One ring, as long as the
  highest limit needs, serves every limit of every rule set that counts in a stage. Luminance and
  red each have their detection and counting stages.
- With `flash_maps` in its options, each counting stage also adds the runs its count starts to square
  cells of the picture. Each rule set's result then has the flash map of its stages, and no verdict
  depends on it
  ([ADR 0591](../adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md)). The
  map reads the runs from the count after each frame
  ([ADR 0608](../adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md)).
- The relaxed tier and the scene changes of the NHK/JBA guideline are evaluated per rule set:
  the scene changes after detection, the tier after counting. The tier reads the eleven-place
  rings of the guideline's luminance transitions and keeps the strength of each pixel's newest
  run ([ADR 0086](../adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md)).
  Scene changes keep two bits per pixel, the direction it went in the last change of the picture
  (ADR 0530).
  Both are measured on the whole frame from every transition, so the analysis refuses a rule set
  that combines either with a window or an admission rule.
- Photometry gives luminance and the saturated-red flag. The chromaticity is no plane: the
  analysis keeps the R'G'B' code values of the frames it compares with and computes the
  chromaticity of a pixel only when its flag differs from an earlier sample. A pixel without
  chromaticity is the black of this page
  ([ADR 0067](../adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md)).
- A red flash rule holds its clause, its chromaticity distance and a note on the evidence for
  it, and takes the lookback, the count, the merge interval, the admission rule and the area
  limit with its window from the luminance rule
  ([ADR 0068](../adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md)).
- A failure is one unbroken span of frames at which the flash area is over the area limit
  ([ADR 0066](../adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md)). Its
  count is the highest of its frames
  ([ADR 0532](../adr/0532-a-failure-reports-its-highest-count.md)). Where the limit is measured
  in a window, the failure's area is the most a single window holds, and the failure names the
  first such window in row order. Under the Trace proposal the area is every pixel over the
  count, and no window is named.
- A result names the photometric model its verdict used, and the analysis the colour description
  it measured, so a report can say which display a verdict assumed. A file with wrong tags is
  measured as its tags say: PQ content without tags is read as SDR video.
- A failure names the limit it breaks: the flash limit, one of the three limits of the relaxed
  tier, or the limit on scene changes. A result lists warnings: a pass through the relaxed tier
  ([ADR 0087](../adr/0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)),
  [extended flashing](#extended-flashing) and
  [possible flashes on moving objects](#possible-flashes-on-moving-objects).
- A result lists the interpretations it relied on: those of the content's kind, the merge of fast
  flashes only when a run merged, the rule for red against black only when a red transition against
  black was found
  ([ADR 0069](../adr/0069-a-result-names-what-the-red-rule-rests-on.md)), the scaled window or
  the field of a stated screen, whichever sized the window, the fine pattern test only when
  it dropped a transition, the rules of the relaxed tier only when the tier decided, the start
  of the tier's duration only when a pixel had more transitions in the tier's first second than
  its ring keeps, and that motion counts as flashing only when enough of a failure's
  transitions balance ([balanced transitions](#balanced-transitions-of-a-failure)).
- A failure says which interpretations it rests on: `Failure::lenient` holds the lenient readings
  that each remove it alone, which the result names in `rests_on`, and whether the lenient readings
  the rule set evaluates remove it together. The result gives the verdict under those readings in
  `verdict_under_lenient_readings`. The variants of `LenientReading` cover the flash and pattern readings that the analysis evaluates.
  Every other interpretation is classed as having no lenient reading to test, as needing a stage of
  the analysis run a second time, or as already applying the more lenient reading. To evaluate them,
  a run carries a bit for whether it started after a pause, a counting stage of ITU-R or Ofcom
  notes the runs that pixels over the limit drop from their rings
  ([ADR 0449](../adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md)), one
  of Ofcom keeps the newest two runs of each direction less than 9 frames apart, and the relaxed tier keeps whether its newest
  strong run started after a pause
  ([ADR 0165](../adr/0165-a-failure-says-which-interpretations-it-rests-on.md)).

- `seizurecheck-core` takes frames and knows nothing about files or FFmpeg. The decoder crate turns a
  file into frames with exact timestamps and the colour description.
- Per-pixel state per detector: the earlier luminance samples (two at 30 frames per second, four
  at 60, eight at 120), the same for the red and black flags and the chromaticity, and per kind
  the last transition and the run ring. The code keeps one frame more than the newest frame was
  compared with, because the time of the next frame is not known, keeps the R'G'B' code values in place
  of the chromaticity, and stores a run as its frame number shifted left by two, with a bit for
  its direction and one for whether it started after a pause
  ([ADR 0065](../adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md),
  [ADR 0067](../adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md)).
  While the counting window of one second has at most 26 frames, a counting stage packs its runs into
  fewer bits, unless it merges runs or its leading edges need older ones
  ([ADR 0571](../adr/0571-what-the-flash-stages-still-hold-per-pixel.md)). With a longer window it does so
  only where frames are analysed in groups and the width is a multiple of 64
  ([ADR 0680](../adr/0680-groups-of-frames-count-windows-of-up-to-44-frames-in-bit-slices.md)).
  [Performance](../performance.md#memory-per-pixel) lists what each stage holds per pixel at 30 frames per
  second. Unpacked, a counting stage that Ofcom's rule set uses keeps 8 bytes per pixel more for its close
  pairs of leading edges ([ADR 0165](../adr/0165-a-failure-says-which-interpretations-it-rests-on.md)),
  and one of ITU-R or Ofcom 4 bytes per pixel once a pixel goes over the limit
  ([ADR 0449](../adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md)).
  The totals and the measured figures below come from builds before ADR 0165, ADR 0449 and ADR 0680, and before
  [ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md),
  which keeps one frame more: 6 bytes per pixel for the code values and 5 per photometric model.
- While a count is one below its cap or at it, a tally counts on past the rings, for the bands of rows
  with a pixel that near the limit. It keeps 8 bits per pixel for the count and one bit per pixel for
  each frame of the counting window with a start. An unpacked counter also keeps what its full rings
  drop inside the window: 4 bytes per pixel in the blocks of 64 pixels with a pixel over the limit, and
  one bit per pixel of a band for each frame it dropped a start of. Below the limit the tally takes no
  memory, and time only through the shorter batches that
  [ADR 0532](../adr/0532-a-failure-reports-its-highest-count.md) names.
- Admission and windows add to that: 1 byte per pixel and counting stage for the admitted
  transitions of a frame, 1 byte per pixel for each frame a synchrony gate holds, two at 30
  frames per second for each of the two kinds, and 12 bytes per pixel for three integral images
  that all stages share. With all five rule sets, sRGB content has one photometric model and,
  per kind of flash, two detection stages and four counting stages: 317 bytes per pixel or
  657 MB for 1920 by 1080. SDR video has two models, three detection stages and five counting
  stages per kind: 400 bytes per pixel or 829 MB. PQ and HLG content has one model, three
  detection stages and five counting stages for luminance flashes, and two and four for red
  flashes: 351 bytes per pixel or 728 MB, at any bit depth, since code values take 16 bits each.
  Eight tenths of each figure are the run rings, which exist for both kinds in every video. HLG
  adds its system gamma table of 256 KiB once per analysis.
- Time per 1920 by 1080 frame with all five rule sets, measured like the table in ADR 0065 with
  `cargo run --release -p seizurecheck-core --example analysis_speed` on one core of a shared x86-64
  machine, on the code of the commit that added these lines, before the NHK/JBA guideline:
  27 ms for a still picture, 129 ms when the whole frame flashes between black and
  white, 279 ms between black and red and 302 ms for new noise in every frame, on sRGB content.
  SDR video takes 25, 85, 224 and 305 ms. The machine ran other work at the time: the same run
  measured ITU-R, Ofcom and ISO together at 15, 56, 128 and 126 ms, about twice their figures in
  ADR 0067, so the five rule sets take 1.8 to 2.4 times as long as those three. The peak memory
  was 624 MB and 784 MB. On noise every pixel goes through the fine pattern test or the gate at
  every frame. The same command measures the code of today, and
  [Performance](../performance.md) holds newer figures.
- 10-bit PQ and HLG content with all five rule sets, in one run on the same machine at a load
  of about 2.5: 18.9 and 20.6 ms for a still picture, 76.0 and 77.6 ms when the whole frame
  flashes between black and white, 174.9 and 175.4 ms between black and red, and 312.0 and
  273.3 ms for noise. 10-bit SDR video took 24.2, 81.7, 222.0 and 288.7 ms in the same run. HDR
  content has one photometry stage where SDR video has two, so it is no slower apart from noise
  under PQ. The peak memory was 688 MB, against 784 MB for 10-bit SDR video.
- The NHK/JBA guideline adds 63 bytes per pixel to that, 131 MB for 1920 by 1080: a detection
  stage of its own with the luminance each transition is measured against (1 and 4), a counting
  stage with eleven ring places for its luminance transitions (48, and 1 for the admitted
  transitions), and the strength of each pixel's runs (9, with the byte ADR 0165 added). Its red
  flashes share the stages of ITU-R BT.1702-3, and on PQ and HLG content its luminance
  transitions share ITU-R's detection stage too, so it adds 62 bytes per pixel there
  ([ADR 0086](../adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md)).
  Measured in turn with the five others, on the code of ADR 0086, before that byte, all six hold
  745 MB on sRGB content, 905 MB on SDR video and 807 MB on PQ content, against 623, 782 and
  687 MB, and take up to 1.35 times as
  long: 21 ms for a still picture, 106 ms when the whole frame flashes between black and white,
  216 ms between black and red and 288 ms for noise on sRGB content. The five others take about
  a tenth to a quarter longer than before the guideline's change on frames in which every pixel
  flashes, and the record says what was tried against that. A megabyte is a million bytes in
  these figures and in the two points before. The example prints the peaks in kibibytes.
- The pattern check holds 38 bytes per pixel per detector: the frame maps of the frame and of the
  frame before, each pixel's first and last showing, the stripe moves and the track of the motion
  window, the held polarity and three planes of grey codes of the stillness stage, and the axes a
  plateau claims. The
  detectors scan one after the other and share 25 bytes per pixel more: the chains of one
  direction and what each pixel keeps of the others
  ([ADR 0326](../adr/0326-the-frame-map-is-built-one-direction-at-a-time.md)), the staging plane,
  the returned flags and the plane the motion window writes its new tracks into.
  Under the four rule sets with a pattern rule, a still sRGB frame of 3840 by 2160 has two
  detectors, and when ADR 0302 was written the pattern test of such frames peaked at 179 bytes
  per pixel, 1.48 GB, of which about 12 are the test's own frames and pattern set
  ([ADR 0302](../adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md)).
- Shared in one pass: colour conversion once; photometry once per photometric model; detection
  and counting once per detector, where detectors that differ only in merge interval or admission
  rule share the detection; only the area stage, a relaxed tier, scene changes and the events are
  per rule set.
- A new edition of a standard is data plus tests. It adds a `RuleSet` constant with its own id
  and analysis version and threshold tests on both sides of every limit. Code changes only when an
  edition needs a measurement no rule set has yet.
- Analysis version. Each rule set carries its own counter. A change to a rule set's data, to a
  detector it uses, to a photometric model it uses or to a stage before photometry raises the
  counter of every rule set it can reach.
- Room for regular patterns. The pattern check reads the same luminance planes that
  photometry produces and the same viewing condition, and reports failures through the same
  `Analysis`. Nothing in the flash stages needs to change for it. Its design is the
  [pattern model](pattern-model.md).

## Open points for measurement on real footage

Most of these have no published source. They go to step 2 of the interpretation procedure once the
reference set holds real footage. Each has a fixed place in the design so that settling it changes
one stage or one number.

| Open point | Where it lives | State until measured |
| --- | --- | --- |
| Camera motion: a pan across a high-contrast edge makes per-pixel transitions | motion compensation stage before photometry | the code has no such stage; a candidate that drops transitions which balance inside a box was measured and not adopted, because it passes lights that are lit in turn and coarse noise ([ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md), [motion prototype](../research/motion-prototype.md)); a second one, a shift test with a return test, keeps what flashes failing and was not adopted, because it changes one harmless clip under the broadcast rule sets for eleven chosen values without a source ([ADR 0156](../adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md), [motion, second attempt](../research/motion-second-attempt.md)); a third one, one shift for the whole picture, passes flashes that the tests pin in every form it took and was not adopted ([ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md), [motion, third attempt](../research/motion-third-attempt.md)); a fourth one, a flash measured on the luminance of a region, passes lights of 4 pixels that are lit in turn at every region size that passes the credits crawl and was not adopted ([ADR 0288](../adr/0288-a-flash-measured-on-a-region-is-not-adopted.md), [motion, fourth attempt](../research/motion-fourth-attempt.md)); a review that clears a whole failure passes moving detail that flickers in one form, clears no harmless clip of the reference set that was run in the other, and was not adopted ([ADR 0461](../adr/0461-a-review-of-whole-failures-by-three-conditions-is-not-adopted.md), [motion, eighth attempt](../research/motion-eighth-attempt.md)); the limit that the maker of the Harding FPA published in 2004, and leaving fine balanced changes out along the motion, were not adopted ([ADR 0495](../adr/0495-fine-balanced-changes-stay-in-the-count-along-the-motion.md), [motion, ninth attempt](../research/motion-ninth-attempt.md)); a failure says how many of its transitions balance and, from an eighth on, names that motion counts as flashing ([ADR 0158](../adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md)); a flash on an object that moves is counted over the whole frame ([ADR 0465](../adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)), and every report names some flashes on an object that moves across the picture as not checked ([ADR 0159](../adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)); a large one that this count does not find can draw a warning ([ADR 0463](../adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md)) |
| Film grain and compression noise | spatial pre-filter stage; a tolerance in the new-extreme test of the detector | no filter, tolerance 0 |
| Interlaced video | de-interlacing stage; ITU-R Annex 3 says to de-interlace first | frames are analysed as decoded, both fields woven into one picture; a file the field model admits is also analysed as fields, each shown on its own, and fails when either fails ([ADR 0364](../adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md)); the report of any other interlaced file names flashes between the fields as not checked ([ADR 0159](../adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)) |
| Spatial pre-filtering in general | spatial pre-filter stage | none; a blur would move Trace's WCAG area results across the limit |
| Chromaticity of very dark pixels in a red transition | a luminance floor in the red test | no floor; only pixels with no light at all count as black |
| Balance limit of the WCAG fine-pattern exemption | one constant | 1/4 |
| Extended-flashing warning levels | one rule per rule set | `W >= 4`, or over the count limit on more than 1.5% of the frame, for 80% of 5 s, per kind of flash |

## Tests seizurecheck must generate

Trace's media are all 30 frames per second, sRGB, 8 bit, 1920 x 1080, and leave these untested.
The test generator needs definitions for each, on both sides of the limit:

1. Exactly 25% area, for "more than" and for "or more".
2. Chromaticity distance on both sides of 0.2 by the smallest step 8-bit colours allow, for both
   boundaries. A saturated red against black, and against the darkest grey.
3. Darker state on both sides of 160 cd/m2, and Michelson contrast on both sides of 1/17, under
   ITU-R, Ofcom and ISO for HDR content, WCAG and the Trace proposal. SDR content with both
   states above 160 cd/m2 under ITU-R, Ofcom and ISO.
4. Frame rates other than 30: 24, 24,000/1,001, 25, 30,000/1,001, 50, 60,000/1,001, 60, 120 and
   variable frame times for every limit that counts or times, as the table in the
   [reference set](../reference-set/README.md#synthetic-threshold-tests) shows. Two decoder
   fixtures with variable frame times in Matroska,
   `vfr-seventh-transition-1000-ms-after-the-first.mkv` and
   `vfr-seventh-transition-999-ms-after-the-first.mkv`, put the flash count on both sides of its
   limit through the command. The Matroska fixture with a 1 ms time base for 30,000/1,001 frames
   per second, `h264-ntsc-1ms.mkv`, has its frame times checked and no test takes a verdict from
   it.
5. Fast flashes at 144 and 240 frames per second for ISO and the Trace proposal, and a fast burst
   between slow flashes.
6. SDR video in BT.709 with narrow range at 8 and 10 bit, for BT.1886 under ITU-R and the table
   model under Ofcom: code values on both sides of 20 and 160 cd/m2.
7. PQ and HLG content for every rule set, and 4:2:0 and 4:2:2 files with a colour edge inside a
   pair of pixels, where repeating the chroma sample decides the result.
8. Other resolutions for the scaled windows: 1280 x 720, 3840 x 2160, a 4:3 and a portrait file.
9. NHK/JBA: every row of its table in both columns, the relaxed tier on both sides of each of
   its three limits, red without the tier, and scene changes at 79% and 80% of the frame, 3 and
   4 in a second, in mixed directions.
10. Trace 2024: a small area that sees more than six admitted transitions from two different large
    areas.
11. WCAG: checkerboards of 1, 2, 3, 4 and 5 pixel squares, bars 2, 3 and 4 pixels wide that
    alternate in direction, and white noise.
12. Extended flashing: two flashes a second for 4 s and for 6 s, in luminance and in red, and
    flashing over the count limit on 1.5% of the frame and on 2%. Possible flashes on moving objects:
    a patch that flashes while it moves, on both sides of the area and of the count, and movement
    without a flash.
13. Corrected copies of the Trace definitions that contradict their own lists, see
    [Trace test media](../research/trace-test-media.md).

## Interpretations and what decided them

| Interpretation | Decided by | Record |
| --- | --- | --- |
| sRGB content is decoded with sRGB at 200 cd/m2 under every rule set | step 1b, Trace lists | [ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md) |
| SDR video: BT.1886 under ITU-R, the table model under Ofcom and ISO | the standards' own tables; step 1a for ISO | [ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md) |
| For sampled red comparisons, the Trace proposal, one of the two luminance counts of ITU-R, Ofcom, ISO and NHK/JBA, and NHK/JBA scene changes, a transition must reach the critical difference within 66 ms of the first frame that shows the change | step 1a (the Trace proposal's number, as its source measures it) | [ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md), [ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md) |
| A transition is a new extreme among the earlier samples | stricter reading | [ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md) |
| A transition is dated at the frames in which the pixel changes | step 1b (Trace's synchrony set), kept at every frame rate | [ADR 0071](../adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md) |
| Runs count once, dated by their first member, in a half-open second | step 1b | [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md) |
| A run ends when the pixel's last transition has left the counting window | step 2 | [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md) |
| Pacing allowances have no test of their own, so they apply only when the rises and the falls are both far enough apart; Ofcom's 9 frames are 360 ms | stricter reading, its lenient reading evaluated; step 1a | [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md), [ADR 0449](../adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md) |
| Flash area is the pixels that each exceed the limit | step 1b, step 1c (Harding FPA) | [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md) |
| A flash that moves is counted over the whole frame, by changes that overlap by more than half; luminance and red apart | step 1 for the limits and for areas lit in turn; stricter reading | [ADR 0465](../adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md), [ADR 0601](../adr/0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md) |
| Trace 2024 admits a transition per pixel through the synchrony gate | step 1b; stricter reading for the untested overlap case | [ADR 0046](../adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md) |
| ISO counts runs both before and after merging fast flashes | the plain count catches bursts and the merge catches mixed rates | [ADR 0456](../adr/0456-iso-counts-short-bursts-and-merges-fast-flashes.md) |
| Red: linear share in content primaries, counted apart from luminance, own boundary per rule set; a change between saturated red and black counts | step 1b; the texts; stricter reading for black | [ADR 0048](../adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md) |
| Red: a share of 0.8 or more in the content's own primaries or in BT.709 primaries, the rule read under each test apart | the texts of WCAG and ISO Annex E; stricter reading | [ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md) |
| Windows scale with the frame; a stated viewing condition gives Trace an equal-area square | martinfrancois's decision on the viewing condition; stricter reading; step 1a | [ADR 0049](../adr/0049-flash-area-windows-scale-with-the-frame.md) |
| A window is the 10 degree field rounded up, and the limit a share of the field's own pixels | step 1a for the share of the field; stricter reading for a pixel the field reaches into | [ADR 0444](../adr/0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md) |
| A stated viewing condition is a screen in millimetres seen head-on | geometry of a flat screen; the smallest field is the stricter reading | [ADR 0070](../adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md) |
| A screen stated by its diagonal is taken in the video's own shape | the largest picture of that diagonal gives the smallest window, the stricter reading for flashes | [ADR 0369](../adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md) |
| A screen stated by its diagonal takes the coarse end of the pattern band from a 16:9 screen turned the other way | the smaller picture shows stripes finer, the stricter reading for patterns | [ADR 0442](../adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md) |
| A range of distances measures the windows of both ends | a range fails what either end fails; the stricter reading for flashes in several places | [ADR 0590](../adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md) |
| A size shown at scales the CSS-pixel window in each direction on its own | WCAG's own estimate for web content, on the picture as the page draws it | [ADR 0370](../adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md) |
| On a stated screen WCAG measures the 10 by 7.5 degree rectangle of technique G176 | step 1a, W3C's method for a known display | [ADR 0367](../adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md) |
| An NHK/JBA inversion that undoes the change of the picture before it counts however long it takes | step 1: the text asks for an abrupt change of a scene change alone | [ADR 0530](../adr/0530-an-inversion-counts-however-long-it-takes.md) |
| NHK/JBA percentages are 20 and 40 cd/m2; tiers; scene changes at 80% of the frame | the guideline's HDR reading; step 1c | [ADR 0050](../adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) |
| The duration of the NHK/JBA relaxed tier starts with the second where a pixel had more runs than its ring keeps | step 2: no verdict of the reference set changes, so the stricter reading | [ADR 0086](../adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md) |
| The extended-flashing warning needs 4 runs a second over the area limit for 80% of five seconds, for luminance or for red flashes | step 1c (IRIS for the level; Harding FPA and PEAT for the span and for the two kinds of flash); step 2 pending | [ADR 0051](../adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md), [ADR 0448](../adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md) |
| It also needs only the count limit broken on more than 1.5% of the frame | step 1c (Harding FPA for warning below the area limit; PEAT 1.6 measured for the share); step 2 can't tell the shares apart | [ADR 0472](../adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md) |
| A possible flash on a moving object: more than 6 swings of the lit area in a second, by more than a tenth of the frame where the rule set measures a window | step 1a for the count and the whole-frame areas; measured on the reference footage for the tenth | [ADR 0463](../adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md) |
| The whole frame is analysed | agent choice; no published tool trims a border | [ADR 0036](../adr/0036-analyse-the-whole-frame.md) |
| The ITU-R boundary for bright images is "more than 1/17", for HDR content only | the text: Guideline 1 over the note in Annex 2 | [ADR 0052](../adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md) |
| Ofcom and ISO take that boundary for bright images of HDR content | step 1a (ITU-R BT.1702-3) | [ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md) |
| WCAG fine balanced patterns are dropped by a block test and a balance test | WCAG's text for the size; step 3 for the balance limit | [ADR 0055](../adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md) |
| Motion counts as flashing; a luminance flash failure names it from an eighth of its transitions balanced | step 4, the gap between flashes on a still picture and failures on a moving one | [ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md), [ADR 0158](../adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md) |
