## MODIFIED Requirements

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

## ADDED Requirements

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
