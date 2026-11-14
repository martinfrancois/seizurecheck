# Spec Delta

## MODIFIED Requirements

### Requirement: Photometric model follows the content and the assumed display

The analysis core SHALL choose the photometric model from the transfer function of the content
and the display a rule set assumes for SDR video. sRGB content uses the sRGB model under either
display. SDR video uses the BT.1886 model or the Ofcom table model. PQ content uses the PQ model
and HLG content the HLG model under every rule set. This is an interpretation, recorded in ADR
0042.

#### Scenario: sRGB content

- **WHEN** the content has the sRGB transfer function and the display is the Ofcom table
- **THEN** the model is sRGB

#### Scenario: SDR video on a BT.1886 display

- **WHEN** the content is SDR video and the display is BT.1886
- **THEN** the model is BT.1886

#### Scenario: SDR video on the Ofcom table

- **WHEN** the content is SDR video and the display is the Ofcom table
- **THEN** the model is the Ofcom table model

#### Scenario: PQ and HLG content

- **WHEN** the content has the PQ or the HLG transfer function, under either display
- **THEN** the model is PQ or HLG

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
  the three SDR models
- **THEN** the frame is refused

#### Scenario: A PQ frame of Y'CbCr

- **WHEN** a 10-bit narrow-range BT.2020 Y'CbCr 4:2:0 frame with the PQ transfer function is
  measured under the PQ model
- **THEN** each pixel has the luminance of the R'G'B' its conversion gives

## ADDED Requirements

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

Under the HLG model the analysis core SHALL give each pixel its luminance on the reference display
of ITU-R BT.2100 Table 5: peak 1,000 cd/m2, black 0, system gamma 1.2, in units of 1/65,536 cd/m2.
The system gamma SHALL act on the scene luminance of the pixel, the weighted sum of the scene
light of its components, through a table. This is an interpretation, recorded in ADR 0090.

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

## REMOVED Requirements

### Requirement: HDR content is refused until its models exist

**Reason**: PQ and HLG content now have photometric models.

**Migration**: `PhotometricModel::for_content` returns the model directly, PQ or HLG for such
content.
