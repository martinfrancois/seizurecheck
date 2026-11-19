# frame-input Specification

## Purpose
What a decoded video frame must hold before the analysis accepts it: its size, samples, timing and
colour description. A decoder or a test generator builds frames to this contract, and the analysis
core refuses any frame that breaks it instead of guessing.

## Requirements

### Requirement: Bit depth from 8 to 16

The analysis core SHALL accept frames whose samples have a bit depth of 8, 9, 10, 11, 12, 13, 14,
15 or 16 bits, and SHALL refuse any other bit depth with an error that states the depth.

#### Scenario: Lowest supported depth

- **WHEN** a bit depth of 8 is requested
- **THEN** the depth is accepted and its highest code value is 255

#### Scenario: Highest supported depth

- **WHEN** a bit depth of 16 is requested
- **THEN** the depth is accepted and its highest code value is 65,535

#### Scenario: Below the lowest depth

- **WHEN** a bit depth of 7 is requested
- **THEN** the depth is refused with an error that names 7

#### Scenario: Above the highest depth

- **WHEN** a bit depth of 17 is requested
- **THEN** the depth is refused with an error that names 17

### Requirement: Frame samples match the frame's size

The analysis core SHALL accept packed R'G'B' only with three samples per pixel and planar
Y'CbCr only with one luma sample per pixel and the exact chroma plane sizes for its layout.
Supported chroma layouts are 4:4:4, 4:2:2, 4:2:0, 4:1:1, 4:1:0 and 4:4:0. Each plane dimension
SHALL round up independently. Empty frames and wrong plane sizes SHALL be refused.

#### Scenario: Packed R'G'B' of the right size

- **WHEN** a frame of 3 by 2 pixels is built from 18 R'G'B' samples
- **THEN** the frame is accepted

#### Scenario: Packed R'G'B' one sample short

- **WHEN** a frame of 3 by 2 pixels is built from 17 R'G'B' samples
- **THEN** the frame is refused with an error that states 18 expected and 17 found

#### Scenario: 4:2:0 chroma of an odd-sized frame

- **WHEN** a 4:2:0 frame of 5 by 3 pixels is built from 15 luma samples and chroma planes of 6
  samples each
- **THEN** the frame is accepted

#### Scenario: Chroma plane of the wrong size

- **WHEN** a 4:2:0 frame of 5 by 3 pixels is built with a Cb plane of 4 samples
- **THEN** the frame is refused with an error that names the Cb plane

#### Scenario: Empty frame

- **WHEN** a frame with a width of 0 is built
- **THEN** the frame is refused

#### Scenario: Additional layouts at odd dimensions

- **WHEN** a 5 by 5 frame uses 4:1:1, 4:1:0 or 4:4:0 chroma
- **THEN** each chroma plane has respectively 10, 4 or 15 samples
- **AND** a plane one sample shorter or longer is refused

#### Scenario: Blocks covered by each additional layout

- **WHEN** the layout is 4:1:1, 4:1:0 or 4:4:0
- **THEN** one chroma position covers respectively four by one, four by four or one by two pixels

### Requirement: Sample values fit the bit depth

The analysis core SHALL refuse a frame that holds a sample above the highest code value of its bit
depth, with an error that names the plane, the value and the highest code value.

#### Scenario: Highest code value

- **WHEN** a 10-bit frame holds a sample of 1,023
- **THEN** the frame is accepted

#### Scenario: One above the highest code value

- **WHEN** a 10-bit frame holds a sample of 1,024
- **THEN** the frame is refused with an error that names the value 1,024 and the limit 1,023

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

### Requirement: Exact timestamps

A frame SHALL carry its presentation timestamp as a whole number of ticks together with a time
base, the length of one tick in seconds as a fraction of two whole numbers above zero. The analysis
core SHALL keep both as given and SHALL NOT round the timestamp to a floating-point number of
seconds.

#### Scenario: A frame of a 30,000/1,001 frames-per-second video

- **WHEN** a frame is built with timestamp 30 and time base 1,001/30,000
- **THEN** the frame reports timestamp 30 and time base 1,001/30,000

#### Scenario: A time base of zero

- **WHEN** a time base is built with a numerator or a denominator of 0
- **THEN** it is refused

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
