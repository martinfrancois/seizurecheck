## MODIFIED Requirements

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

- **WHEN** a frame with the PQ or the HLG transfer function is given to a measurement with any
  SDR model
- **THEN** the frame is refused

#### Scenario: A PQ frame of Y'CbCr

- **WHEN** a 10-bit narrow-range BT.2020 Y'CbCr 4:2:0 frame with the PQ transfer function is
  measured under the PQ model
- **THEN** each pixel has the luminance of the R'G'B' its conversion gives
