## MODIFIED Requirements

### Requirement: Facts of a file

The decoder SHALL open a video file or an animated image by its path and report, before any frame
is taken from it: the container, the codec, the pixel format, which video stream is decoded and
how many the file has, the frame format every frame will have, the time base of the frame
timestamps, and whether the file is an animated image.

#### Scenario: An MP4 file with H.264 video

- **WHEN** an MP4 file with one H.264 stream of 16 by 8 pixels, 8 bits, 4:2:0 and BT.709 tags is
  opened
- **THEN** the container is reported as `mov,mp4,m4a,3gp,3g2,mj2`, the codec as `h264` and the
  pixel format as `yuv420p`
- **AND** the frame format is 16 by 8 pixels at 8 bits, progressive, with the BT.709 colour
  description

#### Scenario: A file that does not exist or is no video

- **WHEN** a missing file, an empty file or a text file is opened
- **THEN** opening fails with an error, and the reason the command prints names the path

### Requirement: A `gAMA` chunk that is not four bytes long

A PNG picture, or the first frame of an animated PNG, whose `gAMA` chunk before its picture data
is not four bytes long MUST end with an error that the decoder does not read the file, whatever
transfer tag its frames carry. ADR 0346 records this interpretation.

#### Scenario: A chunk of five bytes

- **WHEN** an animated PNG has a `gAMA` chunk that holds 45,455 and one byte more
- **THEN** decoding ends with the reason "the gAMA chunk of the PNG holds 5 bytes, where a gamma
  takes 4", and no frame is yielded

#### Scenario: A chunk of three bytes

- **WHEN** an animated PNG has a `gAMA` chunk of three bytes
- **THEN** there is no verdict, and the reason says that the chunk holds 3 bytes

#### Scenario: A chunk of four bytes

- **WHEN** an animated PNG whose only colour chunk is a `gAMA` chunk of four bytes with the
  value 45,455, before its picture data, is analysed
- **THEN** the report names the transfer function `png-gamma-0.45455`

### Requirement: FFmpeg finds the start codes the decoder read

The decoder SHALL compare the start codes it read in each packet of an MPEG-1 or MPEG-2 video
stream with the ones FFmpeg's decoder reports for that packet, before it yields the next frame.
It SHALL end with an error when they differ or FFmpeg reports none, and the error SHALL name the
packet's place in the file when the container gives one. Why:
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: A start code in the data of a slice

- **WHEN** the first slice of a picture holds a coefficient escape with the level 0 whose bits
  form the start code of a second slice, which FFmpeg reads as coefficients
- **THEN** decoding ends with an error that calls the file damaged, at the byte of that packet
  and before a frame of it is yielded, because FFmpeg refuses the level 0 before the start codes
  are compared

#### Scenario: A stream FFmpeg and the decoder read alike

- **WHEN** an MPEG-2 stream comes from FFmpeg's encoder
- **THEN** every frame is yielded

### Requirement: Sequence parameter sets that describe the colours differently

The decoder SHALL end with an error that it does not read an H.264 or HEVC video when a sequence
parameter set cannot be read as far as the colours, or describes others than the first without both
stating every number that differs, in one range. The error SHALL name both. No difference SHALL be
allowed once an H.264 slice uses a set FFmpeg made up or one the stream replaced, or FFmpeg reads a
unit otherwise than the reader beside a made-up set. Why: ADRs 0192, 0340, 0614.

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
- **THEN** decoding ends before a frame is yielded, with an error that it does not read the
  video, which names the full range and BT.709 of the made-up set and no description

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

#### Scenario: Sets that each state their colours

- **WHEN** an H.264 stream whose sets state BT.709 goes on with sets that state BT.601 in the same range
- **THEN** the frames of both are yielded, each with the colours of its own set

#### Scenario: A slice whose picture parameter set names a replaced set

- **WHEN** an H.264 stream brings a sequence parameter set of the same number with other stated colours, and
  a slice follows whose picture parameter set came before it
- **THEN** decoding ends with an error that it does not read the video, which names both descriptions
