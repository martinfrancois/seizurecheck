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

- **WHEN** an AV1 stream tagged BT.709 goes on with pictures tagged BT.601
- **THEN** three frames are yielded and then an error that says the colour tags change from
  BT.709 to BT.601

## ADDED Requirements

### Requirement: Sequence parameter sets that describe the colours differently

The decoder SHALL end with an error that it does not read an H.264 or an HEVC video when one of
its sequence parameter sets states another colour description than the first, or cannot be
read as far as the colours, and SHALL name the two descriptions. Why:
`docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`.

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

### Requirement: In HEVC the sets the base layer uses count

In an HEVC stream the decoder SHALL compare the sequence parameter sets that slices of the base
layer reach through their picture parameter sets, of whichever layer those sets are, as FFmpeg
keeps the sets of all layers in one list by their number.

#### Scenario: A set of another layer that replaces one the base layer uses

- **WHEN** a sequence parameter set of a higher layer that describes other colours takes the
  number of the set the base layer uses, and a slice of the base layer follows
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Sets a higher layer uses alone

- **WHEN** a higher layer, such as the alpha layer of an HEVC file with transparency, has sets
  of its own that describe other colours
- **THEN** the sets are passed over
