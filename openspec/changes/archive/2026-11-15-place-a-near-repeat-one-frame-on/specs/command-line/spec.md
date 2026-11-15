## MODIFIED Requirements

### Requirement: What the decoder decided is listed

Each verdict SHALL list as interpretations what the decoder decided for the file and the file did
not state: colour properties without a tag, frames without a stored time, frames placed by their
decoding time with their count and where they are, transparent pixels put on a backdrop, an
animated image repeated as a loop, frames whose field order differs from the first, packets
without data, the choice of one of several video streams, and a rotation or pixel shape that was
not applied.

#### Scenario: An animated image

- **WHEN** a user checks an APNG file with two or more frames
- **THEN** every verdict lists the interpretation that the image was analysed as a loop

#### Scenario: Frames placed by their decoding time

- **WHEN** a user checks an MP4 file in which two frames after key frames step back and take their
  decoding times
- **THEN** every verdict lists the interpretation that the decoder placed 2 frames one frame after
  the frame before, with the times of the first and the last

#### Scenario: A flash on the frame before a repeated time

- **WHEN** a user checks an MP4 file at 25 frames per second whose frame 8 repeats the stored time
  of frame 7 with a decoding time one tick later, and frame 7 is black between two white frames,
  which makes 7 transitions in one second with it and 5 without it
- **THEN** the ITU-R BT.1702-3 verdict is a fail with 7 transitions in one second, and lists 2
  placed frames

#### Scenario: A frame time that steps back with no other time

- **WHEN** a user checks a Matroska file whose time steps back at frame 9
- **THEN** the command exits with code 2 and says on standard error that when the frame is shown
  is unclear at frame 9
