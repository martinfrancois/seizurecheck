## ADDED Requirements

### Requirement: A container that states other colours than its stream

The decoder SHALL end before the first frame with the error that it does not read the video when
the container states a primaries, transfer function, matrix or range tag whose reading differs
from the one the frames are measured with, naming each such property both ways. It SHALL not
compare the matrix of an R'G'B' picture. Why:
`docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.

#### Scenario: The stream states another transfer function than the MP4 or Matroska container

- **WHEN** an MP4 file and a Matroska file whose container states BT.709 and whose H.264 stream
  states the sRGB transfer function are decoded
- **THEN** each ends before its first frame with the error that the video is not read, naming
  the transfer function bt709 of the container and iec61966-2-1 of the stream

#### Scenario: The container states another transfer function than the stream

- **WHEN** an MP4 file whose `colr` box states the sRGB transfer function and whose stream states
  BT.709 is decoded
- **THEN** it ends before its first frame with the error that the video is not read

#### Scenario: The stream states another range than the container

- **WHEN** an MP4 file whose `colr` box states the narrow range and whose stream states the full
  range is decoded
- **THEN** it ends before its first frame with the error that the video is not read, naming the
  range narrow of the container and full of the stream

#### Scenario: A container tag without a reading

- **WHEN** the container states primaries by a number FFmpeg's reader keeps and seizurecheck has
  no reading for, such as 200, and the frames state BT.709
- **THEN** the decoder ends before the first frame with the error that the video is not read,
  naming the primaries number 200 of the container

### Requirement: Container colours that agree with other tags

A container tag SHALL agree with the frames where seizurecheck reads both alike, the BT.2020 curve
SHALL agree with HLG frames whose parameter sets state it under an alternative transfer message,
and in MXF gamma 2.2 and 2.8 SHALL agree. With the
constant-luminance matrix, a container curve the matrix cannot be undone with SHALL differ. Why:
`docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.

#### Scenario: Two tags of one curve

- **WHEN** an MP4 file whose `colr` box states the BT.709 transfer function and whose stream
  states the one of SMPTE 170M is decoded
- **THEN** all its 9 frames are decoded

#### Scenario: The BT.2020 curve beside HLG

- **WHEN** an H.264 or HEVC file whose container and sequence parameter sets state the BT.2020
  transfer function and whose alternative transfer characteristics messages name HLG is decoded
- **THEN** its frames are decoded and measured as HLG

#### Scenario: HLG in the parameter sets under a BT.2020 container

- **WHEN** an HEVC file whose `colr` box states the BT.2020 transfer function and whose sequence
  parameter sets and alternative transfer characteristics messages both state HLG is decoded
- **THEN** the decoder ends before the first frame with the error that the video is not read,
  naming the transfer function bt2020-10 of the container and arib-std-b67 of the stream

#### Scenario: The one MXF label of both gammas

- **WHEN** an MXF file whose MPEG-2 stream states the transfer function of gamma 2.8, which
  FFmpeg reads from the MXF label as gamma 2.2, is decoded
- **THEN** all its 3 frames are decoded

#### Scenario: A curve the constant-luminance matrix cannot be undone with

- **WHEN** the frames state the constant-luminance matrix of BT.2020 and the BT.709 transfer
  function, and the container states the same matrix and the transfer function of SMPTE 240M
- **THEN** the decoder ends before the first frame with the error that the video is not read,
  naming the transfer function smpte240m of the container

## MODIFIED Requirements

### Requirement: Stated colour tags

The decoder SHALL take each colour property a file states as stated and mark it as stated, unless
the container states another value for it, which the requirement "A container that states other
colours than its stream" refuses. It SHALL refuse a file that states a value the analysis core has
no counterpart for, with an error that names the property and the value.

#### Scenario: A file that states all four properties

- **WHEN** a file tagged BT.2020 primaries, PQ transfer, BT.2020 non-constant matrix and narrow
  range is opened
- **THEN** the colour description holds those four values and all four are marked as stated

#### Scenario: Primaries without a counterpart

- **WHEN** a file tagged with the BT.470 System M primaries is opened
- **THEN** opening fails with an error that names the primaries and the tag `bt470m`

#### Scenario: A tag number without a name

- **WHEN** an MPEG-2 stream whose primaries tag is the number 200 is opened
- **THEN** opening fails with an error that names the primaries and the number 200

#### Scenario: Display P3 primaries with independently stated transfer and matrix

- **WHEN** the original FFV1 fixture tagged `smpte432`, BT.709 transfer, BT.709 matrix and narrow range is decoded
- **THEN** its one frame has `P3D65`, SDR video transfer, BT.709 matrix and narrow range, all marked as stated
- **AND** every sample equals the generated source
- **AND** BT.1886 photometry at 200 cd/m2 gives luminance 9407549 and 502775 units of 1/65536 cd/m2 at pixels 0 and 8 of the first row

#### Scenario: Unsupported matrices remain refused

- **WHEN** a Y'CbCr frame states the ICtCp matrix
- **THEN** the decoder refuses it by the name `ictcp`

#### Scenario: FCC with independent colour tags

- **WHEN** generated Y'CbCr files state FCC with BT.470BG primaries and SDR transfer in narrow range, or P3-D65 primaries and sRGB transfer in full range
- **THEN** each property is retained and marked as stated
- **AND** the decoder preserves every source sample
- **AND** conversion uses FCC weights 0.30, 0.59 and 0.11, not BT.601 weights

#### Scenario: Equal-depth YCgCo with stated primaries

- **WHEN** a planar file states matrix code 8, equal component bit depths and supported primaries
- **THEN** the decoder retains YCgCo, the primary set, transfer and range independently
- **AND** every decoded source sample is preserved
- **AND** conversion follows the equal-depth inverse in H.273 V4 section 8.3, equations 54 to 57

#### Scenario: Cinema-white P3 keeps its independent tags

- **WHEN** a generated SMPTE431 file states SDR, PQ or HLG transfer, a supported matrix and range
- **THEN** decoding preserves all four properties and every source sample
- **AND** the primary set is `Primaries::P3Cinema`, distinct from `Primaries::P3D65`
- **AND** HLG remains `Transfer::Hlg` even though analysis refuses that combination
- **AND** SMPTE431 implies neither gamma 2.6, 48 cd/m2, XYZ storage nor full range
