## MODIFIED Requirements

### Requirement: Frames in presentation order with unchanged code values

The decoder SHALL yield the frames of the stream one at a time, in the order they are shown, as
frames the analysis core accepts. Every frame SHALL have the frame format reported for the file.
The code values SHALL be the ones the decoder produced: no colour conversion, no scaling and no
change of bit depth.

#### Scenario: A lossless file

- **WHEN** a file encoded without loss from a known picture sequence is decoded
- **THEN** every sample of every frame equals the sample of the source

#### Scenario: A stream stored out of presentation order

- **WHEN** an H.264 file with B-frames at 25 frames per second in a time base of 1/12,800 s is
  decoded
- **THEN** the timestamps of the frames are 0, 512, 1,024 and so on, each higher than the one
  before

#### Scenario: The picture size changes inside a stream

- **WHEN** the third picture of a stream is 16 by 8 pixels after two of 64 by 32
- **THEN** two frames are yielded and then an error that says the picture size changes from 64 by
  32 to 16 by 8 at frame 2

#### Scenario: The pixel format changes inside a stream

- **WHEN** a stream of 4:2:0 pictures goes on with 4:2:2 pictures
- **THEN** decoding ends with an error that says the pixel format changes from `yuv420p` to
  `yuv422p`

#### Scenario: The colour tags change inside a stream

- **WHEN** a ProRes stream tagged BT.709 goes on with pictures tagged BT.601
- **THEN** three frames are yielded and then an error that says the colour tags change from
  BT.709 to BT.601

## ADDED Requirements

### Requirement: Headers of other codecs that describe the colours differently

The decoder SHALL end with an error that it does not read an AV1, MPEG-4 Part 2, PNG or Motion
JPEG video when a header that states its colours (a sequence header, a visual object header, the
colour chunks of a picture, the comment `CS=ITU601`) differs from the first or cannot be read as
far as the colours, and the error SHALL name both. Why:
`docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

#### Scenario: Colours stated after a header that states none

- **WHEN** an AV1 or an MPEG-4 Part 2 stream of three frames whose headers describe no colours
  goes on with three frames whose headers describe BT.709, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names both
  descriptions

#### Scenario: Colour chunks in some PNG pictures

- **WHEN** a stream of three PNG pictures without colour chunks goes on with three pictures with
  a `gAMA` and a `cICP` chunk, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names the chunks

#### Scenario: The range comment in some Motion JPEG pictures

- **WHEN** a Motion JPEG stream of three pictures with the comment `CS=ITU601` goes on with three
  full-range pictures without it, or the other way round
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Headers that describe the colours alike

- **WHEN** two AV1 streams, two MPEG-4 Part 2 streams, two PNG streams or two Motion JPEG
  streams whose headers describe the colours alike are joined
- **THEN** the six frames are yielded

#### Scenario: MPEG-4 frames before the first visual object header

- **WHEN** an MPEG-4 Part 2 stream has frames before its first visual object header, and that
  header states colours
- **THEN** decoding ends with an error that it does not read the video
