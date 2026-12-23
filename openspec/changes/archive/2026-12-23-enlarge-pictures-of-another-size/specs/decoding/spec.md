## ADDED Requirements

### Requirement: Pictures of another size

The decoder SHALL bring a picture that is smaller than its frames and has their shape, up to 1 part in 100,
to their size in one step, by repeating whole columns and rows. At a larger one it SHALL end with an error
that names the size in square pixels, and it SHALL read a file at a size it is given. Any other change of
the size SHALL end the decoding. Why:
`docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md`.

#### Scenario: Columns one pixel wide

- **WHEN** columns that are black and white in turn go from 96 by 72 pixels to 64 by 48
- **THEN** each enlarged row repeats one black and two white columns, and no column is grey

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
- **THEN** decoding ends with an error that says the size changes the colours the video is read in, also where
  the size is given

#### Scenario: A later picture states pixels that are not square

- **WHEN** larger JPEG pictures state in their headers that their pixels are not square
- **THEN** decoding ends with an error that says so

#### Scenario: A reason to refuse the file comes before the size changes

- **WHEN** eight pictures of one size, of which the last four are interlaced or have another pixel shape than
  the first four, come before smaller ones
- **THEN** eight frames are yielded and then an error that says why

## MODIFIED Requirements

### Requirement: Frames in presentation order with unchanged code values

The decoder SHALL yield the frames of the stream one at a time, in the order they are shown, as
frames the analysis core accepts. Every frame SHALL have the frame format reported for the file.
The code values of a picture of that size SHALL be the ones the decoder produced: no colour
conversion, no scaling and no change of bit depth.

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
