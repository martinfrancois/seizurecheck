# Spec Delta

## ADDED Requirements

### Requirement: A stream FFmpeg decodes with a parameter set it made up

Where the first slice of an H.264 stream uses a sequence parameter set FFmpeg made up, the decoder SHALL
take the frames' colours from the tags of the container and, for those it does not state, from the rule
for files without colour tags. It SHALL not read the video where the container states the full range or an
alternative transfer characteristics message names a transfer function.
Why: `docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md`.

#### Scenario: A container that states no range

- **WHEN** an AVC-Intra stream without parameter sets, 960 by 720 pixels, in a MOV or an MXF file that
  states no colours is decoded
- **THEN** its three frames have the narrow range and BT.709, and the file is reported as one that states
  no colours

#### Scenario: A container that states the narrow range

- **WHEN** the descriptor of an MXF file states the levels 64, 940 and 897 over such a stream
- **THEN** its three frames have the narrow range, which is marked as stated

#### Scenario: A container that states the full range

- **WHEN** the descriptor of an MXF file states the levels 0, 1023 and 1024 over such a stream, or the
  `colr` box of an MP4 file that the ffmpeg program copied from one states the full range
- **THEN** decoding ends before the first frame with an error that says that the container does not show
  the range of the picture

#### Scenario: Several decoder threads

- **WHEN** such a stream is decoded on one thread and on four
- **THEN** both give the same frames and the same colours

## MODIFIED Requirements

### Requirement: Sequence parameter sets that describe the colours differently

The decoder SHALL end with an error that it does not read an H.264 or HEVC video when a sequence
parameter set states another colour description than the first, naming both, or cannot be read
that far. A set FFmpeg made up, in the first configuration of an H.264 stream, SHALL count from
the first slice that uses it or the first unit FFmpeg reads otherwise than the reader. Why: ADR
0192 and
`docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md`.

#### Scenario: Colours stated after a set that states none

- **WHEN** an H.264 or an HEVC stream of three frames whose sets describe no colours goes on with
  three frames whose sets describe BT.709, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names both
  descriptions

#### Scenario: A full range alone after a set that states no colours

- **WHEN** an H.264 stream whose sets describe no colours goes on with sets that state the full
  range and no colours
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Sets that describe the colours alike

- **WHEN** two H.264 or two HEVC streams whose sets describe BT.709 are joined
- **THEN** the six frames are yielded

#### Scenario: A made-up set that the stream replaces

- **WHEN** an H.264 stream in MXF that is 1920, 1440, 1280 or 960 pixels wide, progressive or
  interlaced, carries sets of its own that state the narrow range and BT.709
- **THEN** its three frames are yielded with the narrow range and BT.709

#### Scenario: AVC-Intra whose own sets describe no colours

- **WHEN** `avc-intra-100.mxf` or `avc-intra-50.mov` is decoded
- **THEN** its three frames are yielded, and the file is reported as one that states no colours

#### Scenario: A copy that holds the made-up set in its configuration record

- **WHEN** `h264-long-gop-copied-from-mxf.mp4`, which the ffmpeg program copied from an MXF file
  whose stream states the narrow range and BT.709, is decoded
- **THEN** its three frames are yielded with the narrow range and BT.709

#### Scenario: AVC-Intra without sets of its own

- **WHEN** `avc-intra-50-without-parameter-sets.mov` is decoded
- **THEN** its three frames are yielded, and the colours of the made-up set do not count for them

#### Scenario: The stream's own sets differ beside a made-up one

- **WHEN** `unproven-colour-description-after-none.mxf`, three frames whose sets describe no
  colours and three whose sets describe BT.709, is decoded
- **THEN** decoding ends after 3 frames with an error that it does not read the video, which
  names no description and the one of BT.709

#### Scenario: A made-up set that a slice used

- **WHEN** `unproven-avc-intra-50-parameter-sets-after-a-frame-without.mov`, whose first frame has
  no sets and whose second frame brings sets that describe no colours, is decoded
- **THEN** decoding ends after 1 frame with an error that it does not read the video, which names
  the full range and BT.709 of the made-up set and no description

#### Scenario: A unit FFmpeg reads otherwise than the reader

- **WHEN** an H.264 stream whose first configuration holds a made-up set brings its own sequence
  parameter set, which states the narrow range and BT.709, and, before or after its own picture
  parameter set, a unit whose header byte has its top bit set, which FFmpeg skips, or a unit
  behind a length that holds the bytes 0, 0, 1, after which FFmpeg reads a unit of its own
- **THEN** decoding ends with an error that it does not read the video, which names the
  description of the stream's own set and the one of the made-up set

#### Scenario: A set of the configuration that FFmpeg did not make up

- **WHEN** an MP4 file whose configuration record holds the made-up set with another level, and
  whose frames bring sets that state the narrow range, is decoded
- **THEN** decoding ends before the first frame with an error that it does not read the video,
  which names both descriptions

### Requirement: Stated colour tags

The decoder SHALL take each colour property a file states as stated and mark it as stated, but for
the files that the requirements "A container that states other colours than its stream" and "A
stream FFmpeg decodes with a parameter set it made up" refuse. It SHALL refuse a file that states
a value the analysis core has no counterpart for, with an error that names the property and the
value.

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

### Requirement: Alternative transfer characteristics messages

The decoder SHALL read an H.264 or HEVC video with the transfer function of its alternative
transfer characteristics messages only where every coded video sequence comes after a message
that names the same transfer function, and SHALL end with an error that it does not read any
other video with such a message. Why, after ADR 0197:
`docs/adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md`.

#### Scenario: An HLG broadcast

- **WHEN** an HEVC stream whose sets state BT.2020 carries a message that names HLG before each
  key frame
- **THEN** every frame is read with the HLG transfer function

#### Scenario: A part without the message

- **WHEN** an HEVC stream with the message goes on with a coded video sequence without it, or
  the other way round
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Messages that name two transfer functions

- **WHEN** an HEVC stream whose messages name HLG goes on with messages that name PQ
- **THEN** decoding ends with an error that it does not read the video, which names both

#### Scenario: An H.264 stream with the message on key frames alone

- **WHEN** an H.264 stream from x264 carries the message before each IDR picture and not before
  the pictures between them, with one slice or two to a picture
- **THEN** every frame is read with the HLG transfer function

#### Scenario: An H.264 coded video sequence without the message

- **WHEN** an H.264 stream with the message goes on with a coded video sequence without it, or
  the other way round
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: A message of an unspecified transfer function

- **WHEN** an H.264 or HEVC stream whose message names HLG goes on with a message whose transfer
  function is unspecified
- **THEN** decoding ends with an error that it does not read the video, which names both

#### Scenario: A message in a stream without parameter sets

- **WHEN** an AVC-Intra stream without parameter sets of its own carries a message that names HLG before
  each picture
- **THEN** decoding ends before the first frame with an error that it does not read the video
