## MODIFIED Requirements

### Requirement: What the decoder decided is listed

Each verdict SHALL list as interpretations what the decoder decided for the file and the file did
not state: colour properties without a tag, frames without a stored time, frames placed by their
decoding time with their count and where they are, transparent pixels put on a backdrop, an
animated image repeated as a loop, frames whose field order differs from the first, packets
without data, the choice of one of several video streams, a turn the file asks for, and a pixel
shape made square.

#### Scenario: An animated image

- **WHEN** a user checks an APNG file with two or more frames
- **THEN** every verdict lists the interpretation that the image was analysed as a loop

#### Scenario: A turned file with non-square pixels

- **WHEN** a user checks an MP4 file that asks for a turn of 90 degrees and states a pixel shape
  of 4:3
- **THEN** every verdict lists the interpretations `picture-turned-as-the-file-asks` and
  `picture-stretched-to-square-pixels`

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

- **WHEN** a user checks a Matroska file whose time steps back at its tenth frame
- **THEN** the command exits with code 2 and says on standard error that when the frame is shown
  is unclear at frame 10

## ADDED Requirements

### Requirement: Pixels that are not square are measured as shown

A file whose pixels are not square SHALL get the verdicts of its picture stretched to square
pixels, under every rule set and viewing condition. A file whose pixel shape stretches the
picture more than 4 times, or whose shape only the header of a picture format states, SHALL get
no verdict and exit with code 2. This is an interpretation, recorded in ADR 0436.

#### Scenario: Fine stripes of HDV

- **WHEN** a user checks 1440 by 1080 pictures of 4:3 pixels with vertical stripes of two light
  columns and one dark one
- **THEN** ITU-R BT.1702-3 fails with a stationary pattern whose shortest period is 4 pixels,
  15.08 cycles per degree
- **AND** the same pictures with square pixels pass ITU-R BT.1702-3

#### Scenario: Coarse stripes of pixels narrower than square

- **WHEN** a user checks 720 by 480 pictures of 10:11 pixels with vertical stripes 88 pixels a
  pair on a screen of 480 by 270 mm viewed from 1000 mm
- **THEN** ITU-R BT.1702-3 fails with a stationary pattern whose shortest period lies inside the
  band of the picture as shown and outside the band of the picture as stored
- **AND** the same pictures with square pixels pass ITU-R BT.1702-3

#### Scenario: A pixel shape of 5:1

- **WHEN** a user checks a file whose pixel shape is 5:1
- **THEN** the command prints that the file states a pixel shape of 5:1 that stretches the
  picture more than 4 times, and that there is no verdict
- **AND** the exit code is 2

#### Scenario: Pixels that only a PNG header states as not square

- **WHEN** a user checks an APNG file whose pHYs chunk states pixels that are not square
- **THEN** the command prints that web browsers show square pixels while the `ffmpeg` program
  stretches the picture, and that there is no verdict
- **AND** the exit code is 2

#### Scenario: An interlaced file of pixels wider than square

- **WHEN** a user checks an interlaced MPEG-2 file of 100 by 64 pixels of 256:225 with a flash
  between its fields
- **THEN** WCAG 2.3.1 fails in the fields, and the report gives the video and the source pictures
  of the field model as 114 by 64
