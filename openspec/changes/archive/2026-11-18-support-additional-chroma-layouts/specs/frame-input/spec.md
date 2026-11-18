## MODIFIED Requirements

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
