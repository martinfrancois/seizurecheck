## RENAMED Requirements

- FROM: `### Requirement: The stored picture is not turned, stretched or de-interlaced`
- TO: `### Requirement: The picture is turned and mirrored as the file asks, not stretched or de-interlaced`

## MODIFIED Requirements

### Requirement: What the file states about itself

The decoder SHALL report the frame rate, the duration, the number of frames, the field order, the
shape of a pixel and the turn and mirror of the container's display matrix where the file states
them, and SHALL report each as absent where it does not.

#### Scenario: A file that states rate, duration and frame count

- **WHEN** an MP4 file of 9 frames at 25 frames per second is opened
- **THEN** the frame rate is reported as 25, the duration as 0.36 s and the number of frames as 9
- **AND** the pixel shape and the display matrix are reported as absent

### Requirement: The picture is turned and mirrored as the file asks, not stretched or de-interlaced

`VideoFile` SHALL yield the frames as stored. `PresentedVideo` SHALL yield every frame turned and
mirrored as the display matrix of the video stream asks, and neither SHALL resample a frame or
apply the pixel shape. `VideoFile` SHALL yield interlaced frames as stored, with the field order
of the first frame in the frame format, and SHALL count later frames whose field order differs.

#### Scenario: A rotated file with non-square pixels

- **WHEN** a file of 16 by 8 pixels whose display matrix asks for a counter-clockwise turn of 90
  degrees and that states a pixel shape of 4:3 is opened
- **THEN** the display matrix is reported as a transpose with the columns reversed, and the pixel
  shape as 4:3
- **AND** the stored frames are 16 by 8 pixels

#### Scenario: Interlaced video

- **WHEN** an interlaced MPEG-2 file with the top field first is decoded
- **THEN** the field order of the frame format is top field first

#### Scenario: The field order changes inside a stream

- **WHEN** three frames with the top field first are followed by three with the bottom field
  first
- **THEN** six frames are yielded and three frames with another field order are counted

## ADDED Requirements

### Requirement: The display matrix is read as the `ffmpeg` program reads it

The decoder SHALL read the display matrix as the `ffmpeg` program reads it: the angle
`av_display_rotation_get` gives, rounded to whole degrees, and the signs of entries 0, 3 and 4. It
SHALL report a rounded angle that is no multiple of 90 degrees as that angle, and a matrix whose
rounded angle is one but that does not move each pixel onto one other pixel as a distortion. The
frames of either SHALL stay as stored. This is an interpretation, recorded in ADR 0365.

#### Scenario: A turn by 45 degrees

- **WHEN** a file asks for a turn by 45 degrees
- **THEN** the display matrix is reported as an angle of 45 degrees
- **AND** the frames `PresentedVideo` yields are those stored

#### Scenario: A turn by 89.6 degrees

- **WHEN** a file asks for a turn by 89.6 degrees, which the `ffmpeg` program shows turned by 90
- **THEN** the display matrix is reported as a distortion
- **AND** the frames `PresentedVideo` yields are those stored

### Requirement: Every shown pixel keeps the samples of the stored pixel it shows

`PresentedVideo` SHALL repeat subsampled chroma to every pixel before it turns or mirrors a frame,
so that every pixel it yields has the samples the analysis reads for the stored pixel it shows. A
4:4:4 frame so equals the frame the `ffmpeg` program shows. That program turns each plane of
4:2:0 on its own, and where the direction it reverses has an odd number of pixels, its chroma
along that direction is one pixel off the luma.

#### Scenario: Each turn and mirror

- **WHEN** a file of 16 by 8 pixels in 4:4:4 asks for a turn by 90, 180 or 270 degrees, with or
  without a horizontal mirror, or for a horizontal mirror alone
- **THEN** each frame `PresentedVideo` yields has the format and the samples of the frame the
  `ffmpeg` program writes for it
- **AND** the frames `VideoFile` yields are those stored
