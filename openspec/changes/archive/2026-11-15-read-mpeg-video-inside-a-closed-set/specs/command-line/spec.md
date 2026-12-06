## ADDED Requirements

### Requirement: B pictures decoded on the word of a closed group are listed

When the decoder yields B pictures that stand before the second I or P picture of an MPEG-1 or
MPEG-2 stream because their group of pictures is marked closed, each verdict SHALL list that as
an interpretation, with the number of pictures.

#### Scenario: One B picture at the start of a closed group

- **WHEN** a user checks an MPEG-2 stream that starts with an I picture and one B picture before
  its second I or P picture, in a group of pictures marked closed
- **THEN** every verdict lists the interpretation that 1 B picture at the start of the MPEG video
  was decoded without the picture before it, and that seizurecheck did not check the mark

## MODIFIED Requirements

### Requirement: No verdict for a file not analysed in full

When the command could not analyse every frame of the file, or of the time range and its margins
when the user gave one, or could not finish what the user asked for, it SHALL exit with code 2,
print nothing to standard output, write no report, and say on standard error what was wrong and
that there is no verdict. Among these cases are a damaged file, also when earlier frames were
analysed, a file with fewer than two frames, an output that cannot be written, and an internal
error.

#### Scenario: A missing file

- **WHEN** a user runs `seizurecheck missing.mp4` and the file does not exist
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error names the file and says there is no verdict

#### Scenario: A file that is not a video

- **WHEN** a user checks a text file
- **THEN** the exit code is 2
- **AND** standard error names the file once, before "cannot open the file"

#### Scenario: A video whose layout seizurecheck does not read

- **WHEN** a user checks an MPEG-2 stream with a field picture
- **THEN** the exit code is 2
- **AND** standard error says that seizurecheck does not read the layout of the video, where, and
  that the stream has a field picture, and does not say that the file is damaged

#### Scenario: A file damaged in its first frame

- **WHEN** a user checks a file whose first frame cannot be decoded
- **THEN** the exit code is 2
- **AND** standard error says the file is damaged at frame 1

#### Scenario: A file damaged near its end

- **WHEN** a user checks an MP4 file cut short inside its last frame
- **THEN** the exit code is 2
- **AND** standard output is empty

#### Scenario: A still image

- **WHEN** a user checks a PNG file with one picture
- **THEN** the exit code is 2
- **AND** standard error says that a still image gets no verdict

#### Scenario: A report that cannot be written

- **WHEN** a user runs `seizurecheck --json /nonexistent/report.json video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty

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

- **WHEN** a user checks a Matroska file whose time steps back at its tenth frame
- **THEN** the command exits with code 2 and says on standard error that when the frame is shown
  is unclear at frame 10
