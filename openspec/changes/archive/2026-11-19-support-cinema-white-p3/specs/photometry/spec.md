## MODIFIED Requirements

### Requirement: Photometric model follows the content and the assumed display

The analysis core SHALL use sRGB for sRGB content, BT.1886 or the Ofcom table for SDR video
according to the rule set's assumed display, and PQ for PQ content. HLG uses the HLG model
except that analysis setup MUST refuse cinema-white P3 before detector allocation. These
interpretations follow ADRs 0042 and 0278; the decoder preserves the stated tags.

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

- **WHEN** the content has PQ transfer, or HLG transfer with primaries other than cinema-white P3, under either display
- **THEN** the model is PQ or HLG

#### Scenario: Cinema-white P3 with HLG has no analysis model

- **WHEN** analysis setup receives `Primaries::P3Cinema` with `Transfer::Hlg`
- **THEN** setup refuses the combination before detector allocation under every rule set
- **AND** no verdict or fresh JSON/HTML report is produced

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

## ADDED Requirements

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
