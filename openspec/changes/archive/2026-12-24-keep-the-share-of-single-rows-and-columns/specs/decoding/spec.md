# Decoding

## ADDED Requirements

### Requirement: Repeated rows and columns keep the share of single ones

Where the decoder repeats whole rows or columns, it SHALL show each stored one as many times as the others or
once more, and near its place. It SHALL choose those shown once more so that every second stored row, and every
third up to every eighth, keeps nearly the share of the picture that it has as stored, and columns alike.
The pattern check SHALL read the picture in which each pixel is the stored one under its centre. This is an
interpretation, recorded in ADR 0612.

#### Scenario: A flash in every second row before larger pictures

- **WHEN** every second row of the top 60 % of a picture of 1280 by 720 pixels flashes ten times a second for
  two seconds, and pictures of 1920 by 1080 follow
- **THEN** ITU-R BT.1702-3 gives a fail for a flash over 30 % of the picture

#### Scenario: A flash in every second column of pixels of 3:2

- **WHEN** every second column of the top 60 % of a picture of 1280 by 1080 pixels of 3:2 does so
- **THEN** ITU-R BT.1702-3 gives a fail for a flash over 30 % of the picture

#### Scenario: Fine stripes in pixels of 4:3

- **WHEN** a picture of 1440 by 1080 pixels of 4:3 is full of stripes of two light columns and a dark one, with
  the first, the second or the third of each three columns dark
- **THEN** ITU-R BT.1702-3 gives a fail for a stationary pattern in each of the three

#### Scenario: Fine stripes that slant

- **WHEN** a picture of 360 by 270 pixels of 4:3 is full of stripes that slant, three light and three dark ones in
  every ten pixels of a row, or a picture of 320 by 180 pixels full of stripes that slant by a pixel from row to
  row comes before larger pictures
- **THEN** ITU-R BT.1702-3 gives a fail for a stationary pattern

## MODIFIED Requirements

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
- **AND** `PresentedVideo` yields frames of 8 by 21 pixels, in which the stored columns 1, 5, 8,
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

### Requirement: Pictures of another size

The decoder SHALL bring a picture that is smaller than its frames and has their shape, up to 1 part in 100,
to their size in one step, by repeating whole columns and rows. At a larger one it SHALL end with an error
that names the size in square pixels, and it SHALL read a file at a size it is given. Any other change of
the size SHALL end the decoding. Why:
`docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md`.

#### Scenario: Columns one pixel wide

- **WHEN** columns that are black and white in turn go from 96 by 72 pixels to 64 by 48
- **THEN** each enlarged row has as many white pixels as black ones, to within one column, and no column is grey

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
