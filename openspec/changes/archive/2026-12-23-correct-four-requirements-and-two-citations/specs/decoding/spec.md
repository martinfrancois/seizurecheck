## MODIFIED Requirements

### Requirement: Frames in presentation order with unchanged code values

The decoder SHALL yield the frames of the stream one at a time, in the order they are shown, as
frames the analysis core accepts. Every frame SHALL have the frame format reported for the file.
The code values of a picture of that size SHALL be the ones the decoder produced: no colour
conversion, no scaling and no change of bit depth. Only a picture with opacity gets other code
values, by the requirement "Transparent pixels on a backdrop" (ADR 0076).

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
  "primaries bt709, transfer function bt709, matrix bt709, range narrow" to
  "primaries smpte170m, transfer function smpte170m, matrix smpte170m, range narrow"

### Requirement: A frame number an H.264 stream skips

The decoder SHALL follow H.264 frame numbers with parameter sets it reads itself, as the
decoding library reads them except in the streams ADR 0085 and ADR 0258 name. It SHALL reject a
non-IDR picture whose number is neither that of the last frame others depend on nor its
successor. Numbers 0 and 1 and sequences permitting gaps SHALL NOT be reported. A slice without
readable sets SHALL clear the count without reporting a gap. Active number-property changes
SHALL restart the count under ADR 0265.

#### Scenario: A frame missing from an MP4 file

- **WHEN** an MP4 file holds an H.264 stream of 9 frames that each depend on the one before, and
  the fifth was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 3 to 5

#### Scenario: A frame missing from a bare stream

- **WHEN** the same stream is decoded without a container
- **THEN** decoding ends with the same error

#### Scenario: A frame missing between frames nothing depends on

- **WHEN** a stream of 9 frames holds two frames nothing depends on after each frame that others
  depend on, and its third frame that others depend on was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

#### Scenario: A stream that starts without an IDR picture

- **WHEN** an H.264 stream holds the last 5 frames of a longer stream and starts at a key frame
  that is no IDR picture
- **THEN** 5 frames are yielded and no error

#### Scenario: A frame missing from a stream that starts without an IDR picture

- **WHEN** that stream is decoded without its third packet
- **THEN** decoding ends with an error that says the stream goes from frame number 5 to 7

#### Scenario: Parameter sets that change in the middle of a file

- **WHEN** an FLV file of 10 frames states new parameter sets for its second half, with frame
  numbers of four bits where the first half has five
- **THEN** 10 frames are yielded and no error

#### Scenario: A frame missing after the parameter sets changed

- **WHEN** that file is written without the third frame of its second half
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3
