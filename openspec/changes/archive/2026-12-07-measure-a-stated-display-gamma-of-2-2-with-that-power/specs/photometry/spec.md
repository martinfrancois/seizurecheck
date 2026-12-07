## MODIFIED Requirements

### Requirement: Photometric model follows the content and the assumed display

The analysis core SHALL use sRGB for sRGB content, BT.1886 or the Ofcom table for SDR video
according to the rule set's assumed display, and PQ for PQ content. Content that states a
display gamma of 2.2 uses the 2.2 power in place of BT.1886. HLG uses the HLG model except that
analysis setup MUST refuse cinema-white P3 before detector allocation. These interpretations
follow ADRs 0042, 0278 and 0332; the decoder preserves the stated tags.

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

#### Scenario: PQ and HLG content

- **WHEN** the content has PQ transfer, or HLG transfer with primaries other than cinema-white P3, under either display
- **THEN** the model is PQ or HLG

#### Scenario: Cinema-white P3 with HLG has no analysis model

- **WHEN** analysis setup receives `Primaries::P3Cinema` with `Transfer::Hlg`
- **THEN** setup refuses the combination before detector allocation under every rule set
- **AND** no verdict or fresh JSON/HTML report is produced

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

## ADDED Requirements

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
