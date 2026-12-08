## MODIFIED Requirements

### Requirement: What the decoder decided is listed

Each verdict SHALL list as interpretations what the decoder decided for the file and the file did
not state: colour properties without a tag, frames without a stored time, frames placed by their
decoding time with their count and where they are, transparent pixels put on a backdrop, an
animated image repeated as a loop, frames whose field order differs from the first, packets
without data, the choice of one of several video streams, a turn the file asks for, and a pixel
shape not applied.

#### Scenario: An animated image

- **WHEN** a user checks an APNG file with two or more frames
- **THEN** every verdict lists the interpretation that the image was analysed as a loop

#### Scenario: A turned file with non-square pixels

- **WHEN** a user checks an MP4 file that asks for a turn of 90 degrees and states a pixel shape
  of 4:3
- **THEN** every verdict lists the interpretations `picture-turned-as-the-file-asks` and
  `pixel-shape-not-applied`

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

### Requirement: A picture stored on its side gets the verdicts of the same picture stored upright

A file whose display matrix asks for a turn by 90 degrees SHALL get the verdicts, the findings,
the places and the still frames of a file that stores the same pictures upright, under every rule
set and every viewing condition; the reports SHALL differ only in the file's name, size and
digest and the interpretation of the turn. This is an interpretation, recorded in ADR 0365.

#### Scenario: A flash stored on its side

- **WHEN** a user checks 540 by 960 pictures with a block of 120 by 120 pixels flashing, stored
  upright, and the same pictures stored as 960 by 540 with a turn of 90 degrees in MP4 and in MOV
- **THEN** every rule set passes for all three files, with equal JSON reports apart from the
  file's name, size and digest and the turn's interpretation

#### Scenario: Fine stripes stored on their side

- **WHEN** a user checks 540 by 960 pictures of horizontal stripes 2 pixels a pair, stored upright
  and stored on their side
- **THEN** every rule set passes for each file, with equal reports apart from the file's name,
  size and digest and the turn's interpretation

#### Scenario: Coarse stripes stored on their side under a stated screen

- **WHEN** a user checks 540 by 960 pictures of vertical stripes 70 pixels a pair with a screen
  of 480 by 270 mm viewed from 600 mm, stored upright and stored on their side
- **THEN** ITU-R BT.1702-3, Ofcom and NHK/JBA fail and the other rule sets pass for each file,
  with equal reports apart from the file's name, size and digest and the turn's interpretation,
  and equal still frames

#### Scenario: A flash stored on its side on a small screen

- **WHEN** a user checks the flashing block with a screen of 480 by 270 mm viewed from 200 mm,
  stored upright and stored on its side
- **THEN** WCAG 2.3.1 and the Trace 2024 proposal fail and the other rule sets pass for each file,
  with equal reports apart from the file's name, size and digest and the turn's interpretation,
  and equal still frames

### Requirement: A display matrix that asks for more than a quarter turn and a mirror gets no verdict

A file whose display matrix asks for more than a turn by a multiple of 90 degrees and a mirror
SHALL get no verdict, and the message SHALL say what it asks for. Only a resampling shows such a
picture, as ADR 0365 records.

#### Scenario: A turn by 45 degrees

- **WHEN** a user checks a file whose display matrix asks for a turn by 45 degrees
- **THEN** the command gives no verdict and says on standard error that the file asks a player to
  turn the picture by 45 degrees counter-clockwise

#### Scenario: A turn by 89.6 degrees

- **WHEN** a user checks a file whose display matrix asks for a turn by 89.6 degrees
- **THEN** the command gives no verdict and says on standard error that the file asks a player to
  stretch or slant the picture, or to turn it by a fraction of a degree off a quarter turn
