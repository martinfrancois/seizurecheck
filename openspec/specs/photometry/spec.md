# photometry Specification

## Purpose
How stored colour values become the three quantities every flash rule reads: screen luminance in
cd/m2, the saturated-red flag, and the chromaticity on the CIE 1976 u'v' diagram. All rule sets
share this stage, and its results are identical on every platform.

## Requirements

### Requirement: Y'CbCr is converted to R'G'B' in integers

The analysis core SHALL convert a Y'CbCr pixel to R'G'B' code values of the same bit depth and
range, with the matrix and the range of the frame's colour description: BT.601, BT.709 or BT.2020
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

### Requirement: Subsampled chroma is repeated

For a frame with 4:2:2 or 4:2:0 chroma, every pixel SHALL take the chroma sample whose position
is its own column divided by two, and with 4:2:0 also its own row divided by two, both rounded
down. No chroma value is interpolated, and the field order does not change the rule. This is an
interpretation, recorded in ADR 0056.

#### Scenario: Four pixels share one chroma sample

- **WHEN** a 4:2:0 frame of 4 by 2 pixels has the Cr samples 240 and 128
- **THEN** the four pixels of the left half are converted with Cr 240
- **AND** the four pixels of the right half are converted with Cr 128

### Requirement: Photometric model follows the content and the assumed display

The analysis core SHALL choose the photometric model from the transfer function of the content
and the display a rule set assumes for SDR video. sRGB content uses the sRGB model under either
display. SDR video uses the BT.1886 model or the Ofcom table model. This is an interpretation,
recorded in ADR 0042.

#### Scenario: sRGB content

- **WHEN** the content has the sRGB transfer function and the display is the Ofcom table
- **THEN** the model is sRGB

#### Scenario: SDR video on a BT.1886 display

- **WHEN** the content is SDR video and the display is BT.1886
- **THEN** the model is BT.1886

#### Scenario: SDR video on the Ofcom table

- **WHEN** the content is SDR video and the display is the Ofcom table
- **THEN** the model is the Ofcom table model

### Requirement: HDR content is refused until its models exist

The analysis core SHALL refuse content with the PQ or the HLG transfer function with an error that
names the transfer function. It SHALL NOT measure such content with an SDR model.

#### Scenario: PQ content

- **WHEN** a photometric model is requested for PQ content
- **THEN** the request fails with an error that names PQ

#### Scenario: HLG content

- **WHEN** a photometric model is requested for HLG content
- **THEN** the request fails with an error that names HLG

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
0.8, with R, G and B the linear light of the components in the content's own primaries, after the
transfer function. A pixel without any light is not a saturated red. The definition is an
interpretation under ITU-R BT.1702-3, Ofcom and NHK/JBA, recorded in ADR 0016 and ADR 0048.

#### Scenario: Just above the limit

- **WHEN** the 8-bit sRGB colour (205, 78, 78) is measured, whose red share is 0.8003
- **THEN** it is a saturated red

#### Scenario: Just below the limit

- **WHEN** the 8-bit sRGB colour (204, 78, 78) is measured, whose red share is 0.7985
- **THEN** it is not a saturated red

#### Scenario: Exactly at the limit

- **WHEN** the 10-bit narrow-range colour (992, 115, 584) is measured under the BT.1886 model,
  whose light is 15,052,728, 14,245 and 3,748,937 units, a red share of exactly 0.8
- **THEN** it is a saturated red

#### Scenario: One unit of light below the limit

- **WHEN** the 10-bit narrow-range colour (891, 199, 518) is measured under the BT.1886 model,
  whose light is 11,415,983, 147,333 and 2,706,663 units, a red share of 0.79999999
- **THEN** it is not a saturated red

#### Scenario: Black

- **WHEN** the 8-bit sRGB colour (0, 0, 0) is measured
- **THEN** it is not a saturated red

### Requirement: Chromaticity on the CIE 1976 diagram

The analysis core SHALL give each pixel its u' and v' coordinates in whole units of 1/65,536,
rounded half up, from the tristimulus values of its linear light in the content's primaries. A
pixel without any light has no chromaticity, and the analysis core SHALL say so in place of
coordinates. The matrix is an interpretation, recorded in ADR 0057. So is the rule for black,
recorded in ADR 0048.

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

### Requirement: Exact distance between two chromaticities

The analysis core SHALL give the distance between two chromaticities as an exact whole number, the
sum of the squared differences of u' and of v' in units of 1/65,536. A distance of 0.2 is
171,798,691.84 square units, so no whole number of square units is a distance of exactly 0.2.

#### Scenario: Two colours less than 0.2 apart

- **WHEN** the distance between (139, 50, 50) and (60, 132, 132) is taken
- **THEN** the squared distance is 164,101,288 square units, which is a distance of 0.1955

#### Scenario: Two colours more than 0.2 apart

- **WHEN** the distance between (101, 34, 34) and (9, 63, 63) is taken
- **THEN** the squared distance is 181,938,250 square units, which is a distance of 0.2058

### Requirement: Identical results on every platform

The analysis core SHALL compute luminance, the saturated-red flag and chromaticity in integer
arithmetic from one lookup table per photometric model, bit depth and range. Every such table
SHALL be identical on x86-64 and ARM64 and on Linux, macOS and Windows, and a test SHALL pin the
SHA3-256 digest of each one.

#### Scenario: A table differs on one platform

- **WHEN** the tests run on a platform whose maths library gives a different table entry
- **THEN** the digest test of that table fails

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
  the three SDR models
- **THEN** the frame is refused with an error that names the transfer function
