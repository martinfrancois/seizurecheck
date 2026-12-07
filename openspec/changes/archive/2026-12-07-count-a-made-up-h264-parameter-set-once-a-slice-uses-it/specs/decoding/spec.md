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
- **THEN** its three frames are yielded with the full range and BT.709 of the made-up set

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
