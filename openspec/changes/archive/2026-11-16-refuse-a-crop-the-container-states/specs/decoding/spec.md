## ADDED Requirements

### Requirement: The crop a container states

The decoder SHALL report the crop a container states for the decoded stream, as the number of
rows off the top and the bottom and of columns off the left and the right that FFmpeg reads from
Matroska's `PixelCrop` elements or an MP4 clean aperture, and SHALL report none for a file without
one. It SHALL yield the stored frames, not cropped. Why:
`docs/adr/0204-a-file-whose-container-states-a-crop-gets-no-verdict.md`.

#### Scenario: A Matroska file with PixelCrop elements

- **WHEN** a Matroska file of 64 by 32 pixels whose `PixelCropLeft` and `PixelCropRight` are 16
  is opened
- **THEN** the crop is reported as 0 rows off the top and the bottom and 16 columns off the left
  and the right
- **AND** the frames are 64 by 32 pixels

#### Scenario: An MP4 file with a clean aperture

- **WHEN** that file copied to MP4 by the ffmpeg program, which writes the crop as a clean
  aperture box, is opened
- **THEN** the same crop is reported

#### Scenario: A file without a crop

- **WHEN** the same packets in a Matroska file without `PixelCrop` elements are opened
- **THEN** no crop is reported
