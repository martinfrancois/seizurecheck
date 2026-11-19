## ADDED Requirements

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
