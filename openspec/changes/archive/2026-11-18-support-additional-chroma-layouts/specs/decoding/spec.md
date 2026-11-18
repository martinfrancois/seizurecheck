## MODIFIED Requirements

### Requirement: Pixel formats a frame can hold

The decoder SHALL read every pixel format whose samples are whole numbers of 8 to 16 bits with
the same depth for every component, as R'G'B', as Y'CbCr with 4:4:4, 4:2:2, 4:2:0, 4:1:1, 4:1:0 or 4:4:0 chroma, as
one grey component, or through a palette, in any plane order and byte order with constant component byte steps. It SHALL
refuse any other pixel format with an error that names the format and the reason.

#### Scenario: Lowest depth

- **WHEN** a file with the pixel format `yuv420p`, 8 bits per component, is decoded
- **THEN** the frames are 4:2:0 Y'CbCr at 8 bits

#### Scenario: Highest depth

- **WHEN** a file with the pixel format `rgb48le`, 16 bits per component, is decoded
- **THEN** the frames are R'G'B' at 16 bits

#### Scenario: Below the lowest depth

- **WHEN** a file with the pixel format `rgb565le`, 5 and 6 bits per component, is opened
- **THEN** opening fails with an error that names `rgb565le`

#### Scenario: Above the highest depth

- **WHEN** a pixel format with 17 bits per component is met
- **THEN** it is refused with an error that names the format

#### Scenario: A chroma layout a frame cannot hold

- **WHEN** a pixel-format descriptor requests chroma shifts of three horizontally, or two
  vertically without horizontal subsampling
- **THEN** opening fails with an error that names the format and the unsupported layout

#### Scenario: Additional chroma layouts

- **WHEN** a file with pixel format `yuv411p`, `yuv410p` or `yuv440p` is decoded
- **THEN** its stored luma and chroma samples reach the core unchanged in the matching layout

#### Scenario: Additional layouts at odd dimensions

- **WHEN** any of these layouts has a width and height of 5 pixels
- **THEN** the decoder reads the complete chroma planes including their partial edge blocks
- **AND** conversion maps each pixel to the sample of its block without interpolation

#### Scenario: Floating-point samples

- **WHEN** a file with the pixel format `gbrpf32le` is opened
- **THEN** opening fails with an error that names `gbrpf32le`

#### Scenario: A grey picture that states the identity matrix

- **WHEN** a grey APNG file, which states the identity matrix as PNG does, is decoded
- **THEN** the frames are R'G'B' with three equal components

#### Scenario: A grey video

- **WHEN** a grey FFV1 file is decoded
- **THEN** the frames are 4:2:0 Y'CbCr with neutral chroma
#### Scenario: Packed 4:1:1 needs non-uniform luma steps

- **WHEN** a file uses `uyyvyy411`, whose luma samples alternate byte steps inside each group
- **THEN** opening fails with an error naming the packing and its non-constant byte step
