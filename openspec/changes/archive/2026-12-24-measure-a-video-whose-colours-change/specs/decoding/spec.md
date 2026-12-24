# decoding Specification Delta

## ADDED Requirements

### Requirement: Pictures in other colours

The decoder SHALL give every frame in the colours of the first picture, or in ones the caller names. It SHALL
convert a picture stored in others, keep the light of each pixel, and name the parts of the video. It SHALL end
with an error where the transfer function changes, the primaries change outside SDR video, the matrix cannot be
converted, the video is interlaced, or the tags change in another codec than H.264, HEVC, AV1 and MPEG-4 Part 2.
The record is ADR 0614.

#### Scenario: A video in two colour descriptions

- **WHEN** three pictures stored in BT.709 and three stored in BT.601 are read once in each of the two
- **THEN** each reading yields six frames at the same times, and the three stored in its description keep every
  sample

#### Scenario: A container that states the first colours

- **WHEN** a Matroska file states BT.709 for such an H.264 stream
- **THEN** three frames are yielded and then an error that the container and the stream describe the colours
  differently

#### Scenario: From SDR to HDR

- **WHEN** a video goes from BT.709 to BT.2020 with the PQ transfer function
- **THEN** decoding ends with an error that says the transfer function changes

#### Scenario: Interlaced video

- **WHEN** the colour tags of an interlaced video change
- **THEN** decoding ends with an error that names both descriptions

## MODIFIED Requirements

### Requirement: Frames in presentation order with unchanged code values

The decoder SHALL yield the frames of the stream one at a time, in the order they are shown, as
frames the analysis core accepts. Every frame SHALL have the frame format reported for the file.
The code values of a picture of that size and colour description SHALL be the ones the decoder
produced: no colour conversion, no scaling and no change of bit depth.

#### Scenario: A lossless file

- **WHEN** a file encoded without loss from a known picture sequence is decoded
- **THEN** every sample of every frame equals the sample of the source

#### Scenario: A stream stored out of presentation order

- **WHEN** an H.264 file with B-frames at 25 frames per second in a time base of 1/12,800 s is
  decoded
- **THEN** the timestamps of the frames are 0, 512, 1,024 and so on, each higher than the one
  before

#### Scenario: The picture size changes inside a stream

- **WHEN** the fourth picture of a stream is 16 by 8 pixels after three of 64 by 32
- **THEN** every frame is 64 by 32 pixels, and the notes count the later ones as enlarged

#### Scenario: The pixel format changes inside a stream

- **WHEN** a stream of 4:2:0 pictures goes on with 4:2:2 pictures
- **THEN** decoding ends with an error that says the pixel format changes from `yuv420p` to
  `yuv422p`

#### Scenario: The colour tags change inside a stream

- **WHEN** a ProRes stream tagged BT.709 goes on with pictures tagged BT.601
- **THEN** three frames are yielded and then an error that says the colour tags change from
  BT.709 to BT.601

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

#### Scenario: Sets that each state their colours

- **WHEN** an H.264 stream whose sets state BT.709 goes on with sets that state BT.601 in the same range
- **THEN** the frames of both are yielded, each with the colours of its own set

#### Scenario: A slice whose picture parameter set names a replaced set

- **WHEN** an H.264 stream brings a sequence parameter set of the same number with other stated colours, and
  a slice follows whose picture parameter set came before it
- **THEN** decoding ends with an error that it does not read the video, which names both descriptions

### Requirement: Headers of other codecs that describe the colours differently

The decoder SHALL end with an error that it does not read an AV1, MPEG-4 Part 2, PNG or Motion
JPEG video when a header that states its colours (a sequence header, a visual object header, the
colour chunks of a picture, the comment `CS=ITU601`) differs from the first or cannot be read as
far as the colours, and the error SHALL name both. AV1 and MPEG-4 Part 2 headers of one range
that each state every number in which they differ SHALL be read where FFmpeg reads each. Why: ADRs
0196 and 0614.

#### Scenario: Colours stated after a header that states none

- **WHEN** an AV1 or an MPEG-4 Part 2 stream of three frames whose headers describe no colours
  goes on with three frames whose headers describe BT.709, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names both
  descriptions

#### Scenario: Colour chunks in some PNG pictures

- **WHEN** a stream of three PNG pictures without colour chunks goes on with three pictures with
  a `gAMA` and a `cICP` chunk, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names the chunks

#### Scenario: A colour chunk after the picture data of one PNG picture

- **WHEN** the last of six PNG pictures with a `cICP` and a `gAMA` chunk has its `gAMA` chunk
  after its `IDAT` chunk
- **THEN** decoding ends with an error that it does not read the video, which names the chunks
  of the first picture as "cICP and gAMA" and those of the last as "cICP and IDAT and gAMA"

#### Scenario: The range comment in some Motion JPEG pictures

- **WHEN** a Motion JPEG stream of three pictures with the comment `CS=ITU601` goes on with three
  full-range pictures without it, or the other way round
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Headers that describe the colours alike

- **WHEN** two AV1 streams, two MPEG-4 Part 2 streams, two PNG streams or two Motion JPEG
  streams whose headers describe the colours alike are joined
- **THEN** the six frames are yielded

#### Scenario: An MPEG-4 header after a picture of its packet

- **WHEN** a visual object header with other stated colours follows a picture in the same packet, where
  FFmpeg passes over it
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: MPEG-4 frames before the first visual object header

- **WHEN** an MPEG-4 Part 2 stream has frames before its first visual object header, and that
  header states colours
- **THEN** decoding ends with an error that it does not read the video

### Requirement: Pictures of another size

The decoder SHALL bring a picture that is smaller than its frames and has their shape, up to 1 part in 100,
to their size in one step, by repeating whole columns and rows. At a larger one it SHALL end with an error
that names the size in square pixels, and it SHALL read a file at a size it is given. Unless told how pictures of
another shape fill the frames, it SHALL end at any other change of the size. The record is ADR 0563.

#### Scenario: Columns one pixel wide

- **WHEN** columns that are black and white in turn go from 96 by 72 pixels to 64 by 48
- **THEN** each enlarged row has as many white pixels as black ones, to within one column, and no column is grey

#### Scenario: A picture that grows

- **WHEN** four pictures of 64 by 48 pixels come before four of 96 by 72
- **THEN** four frames are yielded, and then an error that names 96 by 72
- **AND** a second reading at 96 by 72 yields eight frames, of which the first four are enlarged

#### Scenario: A larger picture whose pixels are not square

- **WHEN** pictures of 480 by 270 square pixels come before ones of 640 by 540 pixels of 3:2
- **THEN** decoding ends with an error that names 960 by 540
- **AND** a second reading at that size shows each column of the first pictures twice

#### Scenario: Another shape

- **WHEN** pictures of 64 by 48 pixels come before ones of 96 by 64
- **THEN** decoding ends with an error that says the shape of the picture changes

#### Scenario: An interlaced picture that grows

- **WHEN** interlaced pictures of 64 by 64 pixels come before ones of 96 by 96, or the track of progressive
  ones states a field order
- **THEN** decoding ends with an error that names both sizes, also where the size is given

#### Scenario: A video without colour tags goes from SD to HD

- **WHEN** a video without colour tags goes from 480 to 720 lines
- **THEN** a reading at 720 lines gives every frame in the colours of the first pictures, and names the parts
  read as BT.601 and as BT.709

#### Scenario: An ICC profile beside pictures that go from SD to HD

- **WHEN** a MOV video without colour tags has a Display P3 profile, and its pictures grow from 480 to 720 lines
- **THEN** both parts have the primaries and the transfer function of the profile, and each has the matrix its
  height decides

#### Scenario: A later picture states pixels that are not square

- **WHEN** larger JPEG pictures state in their headers that their pixels are not square
- **THEN** decoding ends with an error that says so

#### Scenario: A reason to refuse the file comes before the size changes

- **WHEN** eight pictures of one size, of which the last four are interlaced or have another pixel shape than
  the first four, come before smaller ones
- **THEN** eight frames are yielded and then an error that says why

#### Scenario: Another reason to refuse the file where the shape changes

- **WHEN** the shape changes after pictures of the first size that are interlaced or state in their headers that
  their pixels are not square
- **THEN** the error names that reason and not the shape
