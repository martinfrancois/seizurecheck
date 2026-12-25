# photometry Specification

## Purpose
How stored colour values become the three quantities every flash rule reads: screen luminance in
cd/m2, the saturated-red flag, and the chromaticity on the CIE 1976 u'v' diagram. All rule sets
share this stage, and its results are identical on every platform.

## Requirements

### Requirement: Y'CbCr is converted to R'G'B' in integers

The analysis core SHALL convert a Y'CbCr pixel to R'G'B' code values of the same bit depth and
range, with the matrix and the range of the frame's colour description: FCC, BT.601, BT.709 or BT.2020
non-constant luminance, narrow or full range. It SHALL use integer arithmetic only, round to the
nearest code value and limit the result to the code values of the bit depth. The form of the
conversion is an interpretation, recorded in ADR 0058.

#### Scenario: Narrow-range white in BT.709

- **WHEN** the 8-bit narrow-range BT.709 pixel Y' 235, Cb 128, Cr 128 is converted
- **THEN** the result is R' 235, G' 235, B' 235

#### Scenario: Narrow-range red in BT.709

- **WHEN** the 8-bit narrow-range BT.709 pixel Y' 63, Cb 102, Cr 240 is converted
- **THEN** the result is R' 235, G' 17, B' 16

#### Scenario: The matrix changes the result

- **WHEN** the 8-bit narrow-range pixel Y' 81, Cb 90, Cr 240 is converted
- **THEN** the result is R' 235, G' 16, B' 15 with the BT.601 matrix
- **AND** the result is R' 253, G' 37, B' 12 with the BT.709 matrix

#### Scenario: A result outside the code values

- **WHEN** the 8-bit narrow-range BT.709 pixel Y' 255, Cb 255, Cr 255 is converted
- **THEN** the result is R' 255, G' 174, B' 255

### Requirement: The luma weights of FCC

FCC MUST use luma weights 0.30, 0.59 and 0.11, as defined by ITU-T H.273 V4, July 2024,
section 8.3, Table 4 and equations 30 to 38 and 45 to 47. Primaries and transfer continue to
control photometry independently, as ADR 0260 records.

#### Scenario: FCC chroma differs from BT.601

- **WHEN** the 8-bit narrow-range FCC pixel Y' 200, Cb 60, Cr 90 is converted
- **THEN** the result is R' 148, G' 249, B' 82

#### Scenario: FCC neutral endpoints

- **WHEN** neutral FCC black or white is converted in either range at 8, 10, 12 or 16 bits
- **THEN** every RGB component retains the input luma code value

### Requirement: Subsampled chroma is repeated

Each pixel SHALL take the chroma sample at its column and row divided by the layout's block
width and height, rounded down. Blocks are two by one for 4:2:2, two by two for 4:2:0, four by
one for 4:1:1, four by four for 4:1:0, and one by two for 4:4:0. No value is interpolated and
field order does not change this rule. ADR 0246 extends the interpretation of ADR 0056.

#### Scenario: Four pixels share one chroma sample

- **WHEN** a 4:2:0 frame of 4 by 2 pixels has the Cr samples 240 and 128
- **THEN** the four pixels of the left half are converted with Cr 240
- **AND** the four pixels of the right half are converted with Cr 128

#### Scenario: A partial four-pixel block at an odd edge

- **WHEN** a 5 by 5 frame uses 4:1:0 chroma
- **THEN** columns 0 through 3 and rows 0 through 3 share the first chroma sample
- **AND** column 4 uses the second chroma column and row 4 uses the second chroma row

#### Scenario: Horizontal and vertical subsampling remain distinct

- **WHEN** a 5 by 5 frame uses 4:1:1 chroma
- **THEN** every row uses its own two chroma samples
- **WHEN** it uses 4:4:0 chroma
- **THEN** every column uses its own sample and adjacent pairs of rows share one chroma row

### Requirement: Photometric model follows the content and the assumed display

The analysis core SHALL use sRGB for sRGB content, BT.1886 or the Ofcom table for SDR video
according to the rule set's assumed display, and PQ for PQ content. Content that states a
display gamma of 2.2 or 2.8 uses that power in place of BT.1886. A PNG that states a gamma uses
its power under every display. HLG uses the HLG model, and analysis setup MUST refuse cinema-white
P3 with HLG. ADRs 0042, 0278, 0332, 0433 and 0441 record these interpretations.

#### Scenario: sRGB content

- **WHEN** the content has the sRGB transfer function and the display is the Ofcom table
- **THEN** the model is sRGB

#### Scenario: SDR video on a BT.1886 display

- **WHEN** the content is SDR video and the display is BT.1886
- **THEN** the model is BT.1886

#### Scenario: SDR video on the Ofcom table

- **WHEN** the content is SDR video and the display is the Ofcom table
- **THEN** the model is the Ofcom table model

#### Scenario: A stated display gamma of 2.2 where SDR video gets BT.1886

- **WHEN** the content states a display gamma of 2.2 and the display for SDR video is BT.1886
- **THEN** the model is the 2.2 power model

#### Scenario: A stated display gamma of 2.2 on the Ofcom table

- **WHEN** the content states a display gamma of 2.2 and the display for SDR video is the Ofcom
  table
- **THEN** the model is the Ofcom table model

#### Scenario: A stated display gamma of 2.8 where SDR video gets BT.1886

- **WHEN** the content states a display gamma of 2.8 and the display for SDR video is BT.1886
- **THEN** the model is the 2.8 power model

#### Scenario: A stated display gamma of 2.8 on the Ofcom table

- **WHEN** the content states a display gamma of 2.8 and the display for SDR video is the Ofcom
  table
- **THEN** the model is the Ofcom table model

#### Scenario: A PNG that states a gamma

- **WHEN** the content is a PNG that states the gamma 0.55556, under either display
- **THEN** the model is the PNG gamma model of 0.55556

#### Scenario: PQ and HLG content

- **WHEN** the content has PQ transfer, or HLG transfer with primaries other than cinema-white P3, under either display
- **THEN** the model is PQ or HLG

#### Scenario: Cinema-white P3 with HLG has no analysis model

- **WHEN** analysis setup receives `Primaries::P3Cinema` with `Transfer::Hlg`
- **THEN** setup refuses the combination before detector allocation under every rule set
- **AND** no verdict or fresh JSON/HTML report is produced

### Requirement: Luminance of sRGB content

Under the sRGB model the analysis core SHALL give each pixel its luminance on a screen with white
at 200 cd/m2, in whole units of 1/65,536 cd/m2: the sRGB transfer function of IEC 61966-2-1 for
each component, weighted 0.2126, 0.7152 and 0.0722 as in the WCAG 2.2 definition of relative
luminance. A relative luminance of 1.0 is 200 cd/m2, so 10% of the maximum is 20 cd/m2 and 80% is
160 cd/m2.

#### Scenario: Just below 20 cd/m2

- **WHEN** the 8-bit full-range grey 89 is measured
- **THEN** its luminance is 1,309,393 units, which is 19.98 cd/m2

#### Scenario: Just above 20 cd/m2

- **WHEN** the 8-bit full-range grey 90 is measured
- **THEN** its luminance is 1,340,103 units, which is 20.45 cd/m2

#### Scenario: Just below 160 cd/m2

- **WHEN** the 8-bit full-range grey 231 is measured
- **THEN** its luminance is 10,473,999 units, which is 159.82 cd/m2

#### Scenario: Just above 160 cd/m2

- **WHEN** the 8-bit full-range grey 232 is measured
- **THEN** its luminance is 10,576,885 units, which is 161.39 cd/m2

#### Scenario: Two greys that Trace's test media expect to stay below 20 cd/m2 apart

- **WHEN** the 8-bit full-range greys 177 and 194 are measured
- **THEN** their luminances are 5,762,675 and 7,071,066 units
- **AND** the difference of 1,308,391 units is below the 1,310,720 units of 20 cd/m2

### Requirement: Luminance of SDR video on a BT.1886 display

Under the BT.1886 model the analysis core SHALL give each pixel its luminance by ITU-R BT.1702-3
Annex 2 Table 1: the signal level `V` of each component raised to the power 2.4, white at
200 cd/m2 and black at 0. For narrow range `V` is 0 at code value 64 and 1 at code value 940 of a
10-bit signal, scaled to the bit depth. A level below 0 counts as 0, and a level above 1 is kept.

#### Scenario: Just below 20 cd/m2

- **WHEN** the 10-bit narrow-range grey 399 is measured
- **THEN** its luminance is 1,304,991 units, which is 19.91 cd/m2

#### Scenario: Just above 20 cd/m2

- **WHEN** the 10-bit narrow-range grey 400 is measured
- **THEN** its luminance is 1,314,360 units, which is 20.06 cd/m2

#### Scenario: Just below 160 cd/m2

- **WHEN** the 10-bit narrow-range grey 862 is measured
- **THEN** its luminance is 10,478,690 units, which is 159.89 cd/m2

#### Scenario: Just above 160 cd/m2

- **WHEN** the 10-bit narrow-range grey 863 is measured
- **THEN** its luminance is 10,510,233 units, which is 160.37 cd/m2

#### Scenario: Nominal white and black

- **WHEN** the 10-bit narrow-range greys 940 and 64 are measured
- **THEN** their luminances are 13,107,200 units, which is 200 cd/m2, and 0 units

### Requirement: Luminance of SDR video on the Ofcom table

Under the Ofcom table model the analysis core SHALL give each pixel its luminance by the curve
fitted to the voltage table of the Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July
2017): `200 * ((v + 19) / 719) ^ 2.2` cd/m2 per component, with `v = 700 * V` millivolts. The
curve is an interpretation, recorded in ADR 0042.

#### Scenario: Just below 20 cd/m2

- **WHEN** the 10-bit narrow-range grey 356 is measured
- **THEN** its luminance is 1,309,334 units, which is 19.98 cd/m2

#### Scenario: Just above 20 cd/m2

- **WHEN** the 10-bit narrow-range grey 357 is measured
- **THEN** its luminance is 1,318,474 units, which is 20.12 cd/m2

#### Scenario: Just below 160 cd/m2

- **WHEN** the 10-bit narrow-range grey 853 is measured
- **THEN** its luminance is 10,479,735 units, which is 159.91 cd/m2

#### Scenario: Just above 160 cd/m2

- **WHEN** the 10-bit narrow-range grey 854 is measured
- **THEN** its luminance is 10,508,122 units, which is 160.34 cd/m2

#### Scenario: Black is not dark

- **WHEN** the 10-bit narrow-range grey 64 is measured
- **THEN** its luminance is 4,426 units, which is 0.07 cd/m2 and rounds to the 0.1 cd/m2 of
  Ofcom's table

### Requirement: Saturated-red flag

The analysis core SHALL flag a pixel as a saturated red when its red share R/(R+G+B) is at least
0.8 (ISO 9241-391:2016, Annex E; WCAG 2.2, definition of general flash and red flash
thresholds) on linear light, in the content's own primaries or in BT.709 primaries. A pixel
without light is not a saturated red. The definition is an interpretation under
ITU-R BT.1702-3, Ofcom and NHK/JBA (ADR 0016, ADR 0048), as is the choice of primaries under
every rule set (ADR 0334).

#### Scenario: Just above the limit

- **WHEN** the 8-bit sRGB colour (205, 78, 78) in BT.709 primaries is measured, whose red share
  is 0.8003
- **THEN** it is a saturated red

#### Scenario: Just below the limit

- **WHEN** the 8-bit sRGB colour (204, 78, 78) in BT.709 primaries is measured, whose red share
  is 0.7985
- **THEN** it is not a saturated red

#### Scenario: Exactly at the limit

- **WHEN** the 10-bit narrow-range colour (992, 115, 584) in BT.709 primaries is measured under the
  BT.1886 model,
  whose light is 15,052,728, 14,245 and 3,748,937 units, a red share of exactly 0.8
- **THEN** it is a saturated red

#### Scenario: One unit of light below the limit

- **WHEN** the 10-bit narrow-range colour (891, 199, 518) in BT.709 primaries is measured under the
  BT.1886 model,
  whose light is 11,415,983, 147,333 and 2,706,663 units, a red share of 0.79999999
- **THEN** it is not a saturated red

#### Scenario: Black

- **WHEN** the 8-bit sRGB colour (0, 0, 0) is measured
- **THEN** it is not a saturated red

### Requirement: Chromaticity on the CIE 1976 diagram

The analysis core SHALL derive u' and v' from linear light in the content's primaries, in units
of 1/65,536 rounded half up. Black has no chromaticity. ADRs 0057 and 0048 record these
interpretations. Cinema-white P3 MUST retain native white x = 0.314, y = 0.351 without D65
adaptation under ADR 0278. Existing primary matrices MUST remain unchanged.

#### Scenario: Red

- **WHEN** the 8-bit sRGB colour (255, 0, 0) is measured
- **THEN** u' is 29,537 units and v' is 34,268 units, which is 0.4507 and 0.5229

#### Scenario: Grey

- **WHEN** the 8-bit sRGB colours (64, 64, 64) and (1, 1, 1) are measured
- **THEN** both have u' 12,966 units and v' 30,693 units, which is 0.1978 and 0.4683

#### Scenario: Black

- **WHEN** the 8-bit sRGB colour (0, 0, 0) is measured
- **THEN** it has no chromaticity

#### Scenario: Black of the Ofcom table

- **WHEN** the 10-bit narrow-range grey 64 is measured under the Ofcom table model, where it has
  0.07 cd/m2 of light
- **THEN** it has the chromaticity of a grey, u' 12,966 units and v' 30,693 units

#### Scenario: Cinema-white P3 white

- **WHEN** equal nonzero linear RGB components use cinema-white P3
- **THEN** the native-white integer matrix gives u' 12502 and v' 31444 units
- **AND** black still has no chromaticity

### Requirement: Exact distance between two chromaticities

The analysis core SHALL give the squared distance between two chromaticities as an exact fraction
of the integer tristimulus values: over the common denominator of the two colours' u' and v', the
sum of the squared differences of the numerators, compared in 256 bits. The u' and v' rounded to
1/65,536 SHALL serve for reading only. This is recorded in ADR 0210.

#### Scenario: Two colours less than 0.2 apart

- **WHEN** the distance between (139, 50, 50) and (60, 132, 132) is taken
- **THEN** it is 0.1955, not more than 0.2

#### Scenario: Two colours more than 0.2 apart

- **WHEN** the distance between (101, 34, 34) and (9, 63, 63) is taken
- **THEN** it is 0.2058, more than 0.2

#### Scenario: The brightest colours of PQ content

- **WHEN** the distance between red and blue of 16-bit PQ content at 10,000 cd/m2 is taken
- **THEN** it is compared without an overflow, and is more than 0.2

### Requirement: Identical results on every platform

The analysis core SHALL compute luminance, the saturated-red flag and chromaticity in integer
arithmetic from one lookup table per photometric model, bit depth and range, and under HLG from
one more table of the system gamma. Every such table SHALL be identical on x86-64 and ARM64 and
on Linux, macOS and Windows, and a test SHALL pin the SHA3-256 digest of each one.

#### Scenario: A table differs on one platform

- **WHEN** the tests run on a platform whose maths library gives a different table entry
- **THEN** the digest test of that table fails

#### Scenario: The SDR tables keep their digests

- **WHEN** the tables of the sRGB, BT.1886 and Ofcom table models are built
- **THEN** each has the digest it had before PQ and HLG were added

### Requirement: Photometry of a whole frame

The analysis core SHALL measure every pixel of a frame into planes of luminance, saturated-red
flags and chromaticity, in row order. It SHALL refuse a frame whose bit depth, range or primaries
differ from the ones the measurement was set up for, and a frame whose transfer function is not
the one the photometric model measures.

#### Scenario: A frame with two pixels

- **WHEN** an 8-bit sRGB frame with the pixels (255, 0, 0) and (64, 64, 64) is measured
- **THEN** the luminance plane holds 2,786,600 and 671,999 units
- **AND** the saturated-red plane holds yes and no

#### Scenario: A frame of another bit depth

- **WHEN** a 10-bit frame is given to a measurement set up for 8 bits
- **THEN** the frame is refused

#### Scenario: sRGB content under a video model

- **WHEN** a frame with the sRGB transfer function is given to a measurement with the BT.1886
  model
- **THEN** the frame is refused

#### Scenario: An HDR frame

- **WHEN** a frame with the PQ or the HLG transfer function is given to a measurement with any of
  the four SDR models
- **THEN** the frame is refused

#### Scenario: A PQ frame of Y'CbCr

- **WHEN** a 10-bit narrow-range BT.2020 Y'CbCr 4:2:0 frame with the PQ transfer function is
  measured under the PQ model
- **THEN** each pixel has the luminance of the R'G'B' its conversion gives

### Requirement: Luminance of PQ content

Under the PQ model the analysis core SHALL give each pixel the luminance the PQ curve of ITU-R
BT.2100 Table 4 codes, up to 10,000 cd/m2, in whole units of 1/65,536 cd/m2, with each component
weighted by the luminance weights of the content's primaries.

#### Scenario: Both sides of 20 cd/m2

- **WHEN** the 10-bit narrow-range greys 376 and 377 are measured
- **THEN** their luminances are 1,297,911 and 1,315,179 units, which is 19.80 and 20.07 cd/m2

#### Scenario: Both sides of 160 cd/m2

- **WHEN** the 10-bit narrow-range greys 551 and 552 are measured
- **THEN** their luminances are 10,483,813 and 10,600,310 units, which is 159.97 and
  161.75 cd/m2

#### Scenario: Both sides of 20 cd/m2 at 12 bit

- **WHEN** the 12-bit narrow-range greys 1506 and 1507 are measured
- **THEN** their luminances are 1,306,520 and 1,310,843 units

#### Scenario: A red in BT.2020 primaries

- **WHEN** the 10-bit narrow-range colour (940, 64, 64) is measured in BT.2020 primaries
- **THEN** its luminance is 172,160,000 units, 0.2627 of the peak, it is a saturated red, and its
  chromaticity is u' 36,478 and v' 33,850 units

### Requirement: Luminance of HLG content

For primary sets admitted to HLG analysis, the analysis core MUST give each pixel its luminance on the reference display
of ITU-R BT.2100 Table 5: peak 1,000 cd/m2, black 0, system gamma 1.2, in units of 1/65,536 cd/m2.
The system gamma SHALL act on the scene luminance of the pixel, the weighted sum of the scene
light of its components, through a table. This is an interpretation, recorded in ADR 0090. ADR 0278 excludes cinema-white P3 from HLG analysis.

#### Scenario: Both sides of 20 cd/m2

- **WHEN** the 10-bit narrow-range greys 361 and 362 are measured
- **THEN** their luminances are 1,307,797 and 1,318,390 units, which is 19.96 and 20.12 cd/m2

#### Scenario: Both sides of 160 cd/m2

- **WHEN** the 10-bit narrow-range greys 686 and 687 are measured
- **THEN** their luminances are 10,457,274 and 10,528,875 units, which is 159.57 and
  160.66 cd/m2

#### Scenario: The system gamma table

- **WHEN** the HLG model is set up
- **THEN** its system gamma table has 65,537 entries, from 0 to 65,536,000 units, one per 1/65,536
  of nominal peak scene luminance, and a scene luminance between two entries lies on the line
  between them, rounded half up

#### Scenario: The system gamma acts on the luminance of the whole pixel

- **WHEN** the 10-bit narrow-range colour (940, 64, 64) is measured in BT.2020 primaries
- **THEN** its luminance is 13,177,187 units, 201.07 cd/m2, which is about 1,000 cd/m2 times
  0.2627 to the power 1.2, and its chromaticity is that of the red primary, u' 36,478 and v'
  33,850 units

### Requirement: HDR signals end at nominal peak and ignore their metadata

Under the PQ and the HLG model the analysis core SHALL take a signal level above 1 as 1, so a code
value above nominal peak shows nominal peak. Mastering-display and content-light-level metadata
SHALL change nothing. This is an interpretation, recorded in ADR 0090.

#### Scenario: PQ code values above nominal peak

- **WHEN** the 10-bit narrow-range greys 940, 941 and 1023 are measured under PQ
- **THEN** each has a luminance of 655,360,000 units, which is 10,000 cd/m2

#### Scenario: HLG code values above nominal peak

- **WHEN** the 10-bit narrow-range greys 940 and 1023 are measured under HLG
- **THEN** each has a luminance of 65,536,000 units, which is 1,000 cd/m2

### Requirement: P3 primaries with the D65 white

The analysis core SHALL measure content in the P3 primaries of SMPTE EG 432-1 with the D65 white,
with the luminance weights of the middle row of their integer matrix: 15,006, 45,334 and 5,196
units. This is an interpretation, recorded in ADR 0090.

#### Scenario: The primaries at the PQ peak

- **WHEN** the 10-bit narrow-range colours (940, 64, 64), (64, 940, 64) and (64, 64, 940) are
  measured as PQ content in P3 primaries
- **THEN** their luminances are 150,060,000, 453,340,000 and 51,960,000 units
- **AND** their chromaticities are (32,529, 34,442), (6,462, 37,858) and (11,497, 10,348) units

### Requirement: Equal-depth YCgCo uses its integer inverse

The core MUST convert equal-depth YCgCo samples by the integer inverse of ITU-T H.273 V4,
July 2024, section 8.3, equations 54 to 57. It MUST preserve bit depth and range and clip each
RGB result to the representable code limits. The same code arithmetic applies in both ranges;
the YCbCr narrow-range chroma scale MUST NOT be applied. Primaries and transfer independently
control photometry. ADR 0275 records the supported subset and missing-primary rule.

#### Scenario: Independent signed chroma

- **WHEN** the 8-bit sample Y 100, Cg 90, Co 200 is converted in either range
- **THEN** RGB is 210, 62, 66

#### Scenario: Exact upper code limit

- **WHEN** the 8-bit sample Y 128, Cg 128, Co 255 is converted
- **THEN** RGB is 255, 128, 1

#### Scenario: Beyond the upper code limit

- **WHEN** the 8-bit sample Y 129, Cg 128, Co 255 is converted
- **THEN** RGB is 255, 129, 2

#### Scenario: Neutral nominal narrow endpoints

- **WHEN** 8-bit neutral samples with Y 16 or 235 and Cg and Co 128 are converted
- **THEN** all RGB components equal Y

### Requirement: Cinema-white P3 analysis

The analysis core MUST represent H.273 V4 colour primaries code 11 using its native white
and its own normalized primary matrix. It MUST NOT substitute D65 or chromatically adapt the
samples. SDR and PQ retain their existing explicit display models and range handling.
Analysis of cinema-white P3 with HLG MUST be refused because its display rendering is not
established. This boundary is an interpretation recorded in ADR 0278.

#### Scenario: Native-white PQ

- **WHEN** equal nominal-peak RGB components use cinema-white P3 and PQ
- **THEN** luminance is 10,000 cd/m2 and chromaticity is the cinema white from its integer matrix
- **AND** P3-D65 retains its existing different white chromaticity

#### Scenario: An unsupported rendering combination

- **WHEN** analysis is requested for cinema-white P3 with HLG
- **THEN** setup refuses the combination before detector allocation
- **AND** the command produces no verdict or fresh JSON/HTML report

#### Scenario: Cinema-white P3 PQ red

- **WHEN** red is at nominal PQ peak and green and blue are black in cinema-white P3
- **THEN** luminance is 137290000 units of 1/65536 cd/m2
- **AND** P3-D65 retains its distinct value of 150060000 units

#### Scenario: SDR uses the existing assumed display

- **WHEN** cinema-white P3 content uses sRGB or SDR video transfer
- **THEN** analysis uses the existing sRGB, BT.1886 or Ofcom table model selected by transfer and rule set
- **AND** primaries imply neither 48 cd/m2 nor gamma 2.6

#### Scenario: Existing inputs retain their results

- **WHEN** an input accepted before cinema-white P3 support is analysed
- **THEN** its constants, transfer tables, formulas and verdicts remain unchanged
- **AND** analysis versions remain unchanged

### Requirement: BT.2020 constant-luminance reconstruction

Matrix 10 with the BT.709-family reconstruction curve MUST follow H.273 V4 section
8.3 equations 66 to 75. It MUST restore nonlinear red and blue with sign-dependent
chroma factors, recover linear green, and encode green with that curve. Conversion
MUST preserve the input depth and range. Integer lookup arithmetic MUST produce
identical results across supported platforms.

#### Scenario: Neutral endpoints

- **WHEN** neutral nominal black or white is converted at any depth from 8 through 16 in either range
- **THEN** every output component equals the input luma code

### Requirement: Constant-luminance excursions

Negative reconstructed light MUST be floored at zero. Positive values above nominal
white MUST continue the curve until final stored-code clipping. This extension is
an interpretation recorded in ADR 0279.

#### Scenario: Quantization excursions

- **WHEN** quantized constant-luminance samples reconstruct a component above nominal white
- **THEN** the component contributes to green recovery before final stored-code clipping
- **AND** the input is not rejected solely for that excursion

#### Scenario: Stored-code boundaries

- **WHEN** reconstructed RGB falls below black or above the maximum stored code
- **THEN** negative light becomes black and final output is limited to the bit depth
- **AND** a value between nominal white and the maximum stored code is retained

### Requirement: Luminance of content that states a display gamma of 2.2

Under the 2.2 power model the analysis core SHALL give each pixel its luminance from the signal
level `V` of each component raised to the power 2.2, the assumed display gamma of ITU-T H.273 V4
(07/2024), 8.2, Table 3, code 4, with white at 200 cd/m2 and black at 0. `V` comes from the code
value as under the BT.1886 model. A level below 0 counts as 0, and a level above 1 is kept. This
is an interpretation, recorded in ADR 0332.

#### Scenario: Just below 20 cd/m2

- **WHEN** the 8-bit full-range grey 89 is measured
- **THEN** its luminance is 1,293,539 units, which is 19.74 cd/m2

#### Scenario: Just above 20 cd/m2

- **WHEN** the 8-bit full-range grey 90 is measured
- **THEN** its luminance is 1,325,730 units, which is 20.23 cd/m2

#### Scenario: Just below 160 cd/m2

- **WHEN** the 8-bit full-range grey 230 is measured
- **THEN** its luminance is 10,445,345 units, which is 159.38 cd/m2

#### Scenario: Just above 160 cd/m2

- **WHEN** the 8-bit full-range grey 231 is measured
- **THEN** its luminance is 10,545,517 units, which is 160.91 cd/m2

#### Scenario: Nominal white and black

- **WHEN** the 8-bit full-range greys 255 and 0 are measured
- **THEN** their luminances are 13,107,200 units, which is 200 cd/m2, and 0 units

#### Scenario: A frame of another transfer function

- **WHEN** a frame of sRGB content, SDR video, PQ or HLG content is measured under the 2.2 power
  model, or a frame that states a display gamma of 2.2 under the sRGB or the BT.1886 model
- **THEN** the measurement is refused and the planes are left as they were

### Requirement: Content in other primaries has a second red test

Content in BT.709 and 525-line BT.601 primaries SHALL have one red test, on its own light.
Content in 625-line BT.601, Display P3, cinema-white P3 and BT.2020 primaries SHALL have a second
one, on the same light in BT.709 primaries, and the flag of a pixel SHALL be that test, which
holds every red of the own test. The light in BT.709 primaries SHALL keep the white of the
content, and a pixel whose red light there is not above zero is not a saturated red. This is
recorded in ADR 0334.

#### Scenario: BT.2020 primaries, both sides of a BT.709 share of 0.8

- **WHEN** the 10-bit narrow-range PQ colour (341, 250, 250) in BT.2020 primaries is measured,
  whose red share is 0.6754 in its own primaries and 0.8014 in BT.709 primaries
- **THEN** it is a saturated red
- **AND** (340, 250, 250), with shares of 0.6723 and 0.7980, is not

#### Scenario: Display P3 primaries, both sides of a BT.709 share of 0.8

- **WHEN** the 8-bit sRGB-coded colour (140, 60, 60) in Display P3 primaries is measured, whose
  red share is 0.7437 in its own primaries and 0.8016 in BT.709 primaries
- **THEN** it is a saturated red
- **AND** (139, 60, 60), with shares of 0.7407 and 0.7985, is not

#### Scenario: 625-line primaries, both sides of a BT.709 share of 0.8

- **WHEN** the 8-bit narrow-range colour (169, 90, 70) in 625-line BT.601 primaries is measured
  under the BT.1886 model, whose red share is 0.7955 in its own primaries and 0.8006 in BT.709
  primaries
- **THEN** it is a saturated red
- **AND** (168, 90, 70), with shares of 0.7929 and 0.7980, is not

#### Scenario: 525-line primaries, both sides of an own share of 0.8

- **WHEN** the 8-bit narrow-range colour (171, 90, 70) in 525-line BT.601 primaries is measured
  under the BT.1886 model, whose red share in its own primaries is just above 0.8
- **THEN** it is a saturated red
- **AND** (170, 90, 70), whose share is just below 0.8, is not

### Requirement: Luminance of content that states a display gamma of 2.8

Under the 2.8 power model the analysis core SHALL give each pixel its luminance from the signal
level `V` of each component raised to the power 2.8, the assumed display gamma of ITU-T H.273 V4
(07/2024), 8.2, Table 3, code 5, with white at 200 cd/m2 and black at 0. `V` comes from the code
value as under the BT.1886 model. A level below 0 counts as 0, and a level above 1 is kept. This
is an interpretation, recorded in ADR 0433.

#### Scenario: Either side of 20 cd/m2

- **WHEN** the 8-bit full-range greys 112 and 113 are measured
- **THEN** their luminances are 1,309,206 units, which is 19.98 cd/m2, and 1,342,199 units,
  which is 20.48 cd/m2

#### Scenario: Either side of 160 cd/m2

- **WHEN** the 8-bit full-range greys 235 and 236 are measured
- **THEN** their luminances are 10,427,674 units, which is 159.11 cd/m2, and 10,552,395 units,
  which is 161.02 cd/m2

#### Scenario: Nominal white and black

- **WHEN** the 8-bit full-range greys 255 and 0 are measured
- **THEN** their luminances are 13,107,200 units, which is 200 cd/m2, and 0 units

#### Scenario: A frame of another transfer function

- **WHEN** a frame of sRGB content, SDR video, content that states a display gamma of 2.2, PQ or
  HLG content is measured under the 2.8 power model, or a frame that states a display gamma of
  2.8 under any model but its own and the Ofcom table model
- **THEN** the measurement is refused and the planes are left as they were

### Requirement: Luminance of a PNG that states a gamma

Under the PNG gamma model the analysis core SHALL give each pixel its luminance from the signal
level `V` of each component raised to the power 100,000 over the value of the `gAMA` chunk, with
white at 200 cd/m2 and black at 0. The exponent SHALL be one IEEE 754 division. An entry above
the largest light a table holds SHALL be held there. ADR 0441 records this interpretation.

#### Scenario: A gamma of 1 / 1.8 on both sides of 20 cd/m2

- **WHEN** the 8-bit full-range greys 70, 71 and 80 of a PNG that states 55,556 are measured
- **THEN** their luminances are 1,279,152, 1,312,232 and 1,626,698 units, which is 19.52, 20.02
  and 24.82 cd/m2

#### Scenario: The gamma FFmpeg 4 and 5 wrote

- **WHEN** the 8-bit full-range greys 78, 79 and 80 of a PNG that states 50,994 are measured
- **THEN** their luminances are 1,284,323, 1,316,812 and 1,349,698 units, which is 19.60, 20.09
  and 20.59 cd/m2

#### Scenario: Nominal white and black

- **WHEN** the 8-bit full-range greys 255 and 0 are measured under either gamma
- **THEN** their luminances are 13,107,200 units, which is 200 cd/m2, and 0 units

#### Scenario: Another gamma or another transfer function

- **WHEN** a frame of a PNG that states 55,556 is measured under the PNG gamma model of 50,994, the
  sRGB model, the Ofcom table model or the 2.2 power model, or an sRGB frame under the PNG gamma
  model
- **THEN** the measurement is refused as a format mismatch
