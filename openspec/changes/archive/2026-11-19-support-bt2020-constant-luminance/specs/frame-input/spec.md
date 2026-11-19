## ADDED Requirements

### Requirement: Constant-luminance frame transfer compatibility

The BT.2020 constant-luminance matrix variant MUST specify the BT.709-family
reconstruction curve. A frame using it MUST have SDR-video transfer. Frame
construction MUST reject a combination with sRGB, PQ or HLG rather than applying
an incompatible reconstruction curve. This restriction does not change any other
matrix or the display model selected for existing SDR content.

#### Scenario: Compatible display transfer

- **WHEN** a planar frame uses the constant-luminance matrix and SDR-video transfer
- **THEN** frame construction accepts the colour combination

#### Scenario: Incompatible display transfer

- **WHEN** a frame uses the constant-luminance matrix and sRGB, PQ or HLG transfer
- **THEN** frame construction returns an error identifying the incompatible transfer

## MODIFIED Requirements

### Requirement: Matrix agrees with the sample layout

The analysis core SHALL accept a packed R'G'B' frame only when its colour description names the
identity matrix, and a planar Y'CbCr frame only when it names the FCC, YCgCo, BT.601, BT.709 or BT.2020
non-constant-luminance or constant-luminance matrix. Constant-luminance also requires
SDR-video transfer. Any other pairing SHALL be refused.

#### Scenario: R'G'B' with a Y'CbCr matrix

- **WHEN** a packed R'G'B' frame is built with the BT.709 matrix
- **THEN** the frame is refused

#### Scenario: Y'CbCr with the identity matrix

- **WHEN** a planar Y'CbCr frame is built with the identity matrix
- **THEN** the frame is refused

#### Scenario: Planar FCC

- **WHEN** a planar Y'CbCr frame names the FCC matrix
- **THEN** its matrix agrees with its layout

#### Scenario: Planar equal-depth YCgCo

- **WHEN** a planar frame names the YCgCo matrix and has supported equal component bit depths
- **THEN** it is accepted with its stored samples unchanged
