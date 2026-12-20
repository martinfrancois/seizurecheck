## MODIFIED Requirements

### Requirement: Photometric model follows the content and the assumed display

The analysis core SHALL use sRGB for sRGB content, BT.1886 or the Ofcom table for SDR video
according to the rule set's assumed display, and PQ for PQ content. Content that states a
display gamma of 2.2 or 2.8 uses that power in place of BT.1886. HLG uses the HLG model except
that analysis setup MUST refuse cinema-white P3 before detector allocation. These
interpretations follow ADRs 0042, 0278, 0332 and 0433; the decoder preserves the stated tags.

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

#### Scenario: PQ and HLG content

- **WHEN** the content has PQ transfer, or HLG transfer with primaries other than cinema-white P3, under either display
- **THEN** the model is PQ or HLG

#### Scenario: Cinema-white P3 with HLG has no analysis model

- **WHEN** analysis setup receives `Primaries::P3Cinema` with `Transfer::Hlg`
- **THEN** setup refuses the combination before detector allocation under every rule set
- **AND** no verdict or fresh JSON/HTML report is produced

## ADDED Requirements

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
