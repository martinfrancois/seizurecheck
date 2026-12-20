## RENAMED Requirements

- FROM: `### Requirement: The picture is turned and mirrored as the file asks, not stretched or de-interlaced`
- TO: `### Requirement: The picture is stretched to square pixels and turned as the file asks, not resampled or de-interlaced`

## MODIFIED Requirements

### Requirement: What the file states about itself

The decoder SHALL report the frame rate, the duration, the number of frames, the field order, the
shape of a pixel and the turn and mirror of the display matrix where the file states them, and
SHALL report each as absent where it does not. The display matrix and the shape of a pixel SHALL
each be the container's, or else the one FFmpeg gives the first decoded picture. This is an
interpretation, recorded in ADR 0432 and ADR 0436.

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

### Requirement: The picture is stretched to square pixels and turned as the file asks, not resampled or de-interlaced

`VideoFile` SHALL yield the frames as stored. `PresentedVideo` SHALL make each frame's pixels
square by repeating whole stored columns or rows, then turn and mirror it as the display matrix
asks, from the container or the pictures. Neither SHALL resample a frame. `VideoFile` SHALL
yield interlaced frames as stored, with the field order of the first frame in the frame format,
and SHALL count later frames whose field order differs. This is an interpretation, recorded in ADR 0365 and ADR 0436.

#### Scenario: A rotated file with non-square pixels

- **WHEN** a file of 16 by 8 pixels whose display matrix asks for a counter-clockwise turn of 90
  degrees and that states a pixel shape of 4:3 is opened
- **THEN** the display matrix is reported as a transpose with the columns reversed, and the pixel
  shape as 4:3
- **AND** the stored frames are 16 by 8 pixels
- **AND** `PresentedVideo` yields frames of 8 by 21 pixels, in which the stored columns 1, 4, 8,
  11 and 14 are shown twice and every sample is a stored one

#### Scenario: Each turn and mirror stated in the pictures

- **WHEN** a file of 16 by 8 pixels in 4:4:4 whose H.264 stream states a turn by 90, 180 or 270
  degrees, or a turn by 0 or 90 degrees with a horizontal or a vertical mirror, in a display
  orientation message of its first picture is decoded
- **THEN** each frame `PresentedVideo` yields has the format and the samples of the frame the
  `ffmpeg` program 9.0.2 shows for the container's display matrix that turns and mirrors the same
  way

#### Scenario: A pixel shape that only a PNG header states

- **WHEN** an APNG file of 16 by 16 pixels whose pHYs chunk states pixels that are not square is
  opened
- **THEN** the pixel shape is reported as absent and as stated only in a picture header
- **AND** `PresentedVideo` yields frames of 16 by 16 pixels

#### Scenario: A pixel shape that stretches the picture more than 4 times

- **WHEN** a file of 16 by 16 pixels of 5:1 is opened
- **THEN** the pixel shape is reported as 5:1
- **AND** `PresentedVideo` yields frames of 16 by 16 pixels

#### Scenario: Interlaced video

- **WHEN** an interlaced MPEG-2 file with the top field first is decoded
- **THEN** the field order of the frame format is top field first

#### Scenario: The field order changes inside a stream

- **WHEN** three frames with the top field first are followed by three with the bottom field
  first
- **THEN** six frames are yielded and three frames with another field order are counted
