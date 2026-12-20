## MODIFIED Requirements

### Requirement: What the file states about itself

The decoder SHALL report the frame rate, the duration, the number of frames, the field order, the
shape of a pixel and the turn and mirror of the display matrix where the file states them, and
SHALL report each as absent where it does not. The display matrix SHALL be the container's, or
else the one FFmpeg gives the first decoded picture, such as the turn of a display orientation
message of an H.264 or HEVC stream. This is an interpretation, recorded in ADR 0432.

#### Scenario: A file that states rate, duration and frame count

- **WHEN** an MP4 file of 9 frames at 25 frames per second is opened
- **THEN** the frame rate is reported as 25, the duration as 0.36 s and the number of frames as 9
- **AND** the pixel shape and the display matrix are reported as absent

#### Scenario: A turn stated in the pictures

- **WHEN** `display-orientation-90.mp4`, whose container has no display matrix and whose H.264
  stream states a turn by 90 degrees counter-clockwise in a display orientation message, or
  `display-orientation-90.hevc`, an HEVC stream that states the same turn, is decoded
- **THEN** the display matrix is reported as a transpose with the columns reversed, as for a
  container's matrix of that turn

### Requirement: The picture is turned and mirrored as the file asks, not stretched or de-interlaced

`VideoFile` SHALL yield the frames as stored. `PresentedVideo` SHALL yield every frame turned and
mirrored as the display matrix asks, whether the container states it or the decoded pictures
carry it, and neither SHALL resample a frame or apply the pixel shape. `VideoFile` SHALL yield
interlaced frames as stored, with the field order of the first frame in the frame format, and
SHALL count later frames whose field order differs.

#### Scenario: A rotated file with non-square pixels

- **WHEN** a file of 16 by 8 pixels whose display matrix asks for a counter-clockwise turn of 90
  degrees and that states a pixel shape of 4:3 is opened
- **THEN** the display matrix is reported as a transpose with the columns reversed, and the pixel
  shape as 4:3
- **AND** the stored frames are 16 by 8 pixels

#### Scenario: Each turn and mirror stated in the pictures

- **WHEN** a file of 16 by 8 pixels in 4:4:4 whose H.264 stream states a turn by 90, 180 or 270
  degrees, or a turn by 0 or 90 degrees with a horizontal or a vertical mirror, in a display
  orientation message of its first picture is decoded
- **THEN** each frame `PresentedVideo` yields has the format and the samples of the frame the
  `ffmpeg` program 9.0.2 shows for the container's display matrix that turns and mirrors the same
  way

#### Scenario: Interlaced video

- **WHEN** an interlaced MPEG-2 file with the top field first is decoded
- **THEN** the field order of the frame format is top field first

#### Scenario: The field order changes inside a stream

- **WHEN** three frames with the top field first are followed by three with the bottom field
  first
- **THEN** six frames are yielded and three frames with another field order are counted

## ADDED Requirements

### Requirement: A video whose pictures ask for two turns is not read

The decoder SHALL refuse a picture that asks for two turns, for another turn than the pictures
before it, or, as a key picture, for no turn after pictures that stated one. The error SHALL say
that the decoder does not read the layout of the video and SHALL name both turns in words. This
is an interpretation, recorded in ADR 0432.

#### Scenario: The container and the pictures disagree

- **WHEN** `unproven-display-orientation-against-the-container.mp4`, whose container asks for a
  turn by 90 degrees clockwise and whose stream asks for a turn by 90 degrees counter-clockwise,
  is decoded
- **THEN** decoding ends with an error before the first frame, which names both turns

#### Scenario: A later picture asks for another turn

- **WHEN** three pictures that ask for a turn by 90 degrees counter-clockwise are followed by three
  that ask for a turn by 90 degrees clockwise
- **THEN** three frames are yielded, and decoding ends with an error that names both turns

#### Scenario: A turn after pictures without one

- **WHEN** three pictures without a turn are followed by three that ask for a turn by 90 degrees
  counter-clockwise
- **THEN** three frames are yielded, and decoding ends with an error that names the turn and says
  the pictures before were shown as stored

#### Scenario: A key picture without a turn after pictures that stated one

- **WHEN** three pictures, the first of which asks for a turn by 90 degrees counter-clockwise, are
  followed by a key picture and two more pictures without a turn
- **THEN** three frames are yielded, and decoding ends with an error that names the turn and says
  that the ffmpeg program keeps it

#### Scenario: Pictures that state no turn after a key picture that states one

- **WHEN** a key picture asks for a turn by 90 degrees counter-clockwise and the pictures after
  it, up to the next key picture, state no turn
- **THEN** each of those frames is turned by 90 degrees counter-clockwise, as the `ffmpeg`
  program shows it
