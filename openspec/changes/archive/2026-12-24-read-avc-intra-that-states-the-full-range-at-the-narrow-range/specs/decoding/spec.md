# Spec Delta

## ADDED Requirements

### Requirement: AVC-Intra whose own set states the full range

Where the set of the first slice is the stream's own and states the full range, and the stream is
AVC-Intra by its MOV sample entry, its MXF label or a set equal to one FFmpeg makes up, the decoder SHALL
take the range from the container, or the narrow range where it states none. It SHALL not read the video
where the container states the full range. Why:
`docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

#### Scenario: A container that states no range

- **WHEN** an AVC-Intra stream whose own set states the full range is decoded from a MOV file, or from an
  MXF file with the label of AVC-Intra class 50, that states no range
- **THEN** its frames have the narrow range, which is not marked as stated

#### Scenario: A set of FFmpeg's table in a container that does not name the format

- **WHEN** a transport stream carries AVC-Intra with a set equal to one FFmpeg makes up
- **THEN** its frames have the narrow range, and the BT.709 of the set is marked as stated

#### Scenario: A container that states the narrow range

- **WHEN** the descriptor of an MXF file states the levels 64, 940 and 897 over such a stream
- **THEN** its frames have the narrow range, which is marked as stated

#### Scenario: A container that states the full range

- **WHEN** the descriptor of an MXF file states the levels 0, 1023 and 1024 over such a stream
- **THEN** decoding ends before the first frame with an error that says that the container does not show the
  range of the picture

#### Scenario: Another intra stream that states the full range

- **WHEN** the same stream is decoded from an MXF file with the label of the High 10 Intra profile
- **THEN** its frames have the full range, which is marked as stated

### Requirement: AVC-Intra whose stated colours change partway

Where later pictures of an AVC-Intra stream state other colours or have another size than the first, the
decoder SHALL give each of them the range that the requirement "AVC-Intra whose own set states the full
range" gives the first, after a seek too. A stream whose sets state two ranges SHALL get the error of any
H.264 stream whose sets do. Why:
`docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

#### Scenario: Two colour descriptions under the full range

- **WHEN** the sets of an AVC-Intra stream state BT.709 for three pictures and BT.601 for the next three,
  all with the full range, and the container states no range
- **THEN** the video has two parts, one in each description, both with the narrow range

#### Scenario: A seek into the second part

- **WHEN** a reader of that file seeks to its fifth picture for a replay
- **THEN** the frame is the one that a reader from the start gives

#### Scenario: Smaller pictures under the full range

- **WHEN** the pictures of an AVC-Intra stream get smaller partway, and all its sets state the full range and
  BT.709
- **THEN** the video has one part, with the narrow range

#### Scenario: The full range from a later picture on

- **WHEN** the sets of an AVC-Intra stream state the narrow range for three pictures and the full range for
  the next three
- **THEN** decoding ends with an error that names both descriptions

## MODIFIED Requirements

### Requirement: Stated colour tags

The decoder SHALL take each colour property a file states as stated and mark it as stated, but for
the full range of AVC-Intra and the files that the requirements "A container that states other
colours than its stream" and "A stream FFmpeg decodes with a parameter set it made up" refuse. It
SHALL refuse a file that states a value the analysis core has no counterpart for, with an error
that names the property and the value.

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
