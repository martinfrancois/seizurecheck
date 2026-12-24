# decoding Specification Delta

## ADDED Requirements

### Requirement: A video whose pictures hold an ICC profile

The decoder SHALL measure a video whose pictures hold an ICC profile, or whose JPEG 2000 header beside the pictures
does, with the colours of that profile, by the rules for an MP4 or MOV video with one. It SHALL end the decoding, as
for a layout it does not read, at a picture that does not hold the profile of the first, and at one whose profile is
not whole. Why:
`docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

#### Scenario: A recognised profile

- **WHEN** each picture of a Motion JPEG, TIFF or JPEG 2000 video without colour tags holds a Display P3 profile, or
  the `jp2h` box of a JPEG 2000 track or a copy of it in the header of a MOV, Matroska, AVI or NUT stream does
- **THEN** the video is measured with the primaries of Display P3 and the sRGB curve

#### Scenario: Another profile

- **WHEN** the pictures hold a profile that is not recognised, also in WebP files joined into one
- **THEN** there is no verdict and the reason names the unsupported ICC profile

#### Scenario: A profile that changes

- **WHEN** the third picture holds another profile than the first two, or the first picture alone holds one
- **THEN** decoding ends at the first picture that differs, with an error that says that the pictures do not all hold
  the same ICC profile

#### Scenario: A part of a profile

- **WHEN** the pictures of a Motion JPEG or JPEG-LS video hold the first of two parts of a profile and not the second,
  also where the track holds a whole one
- **THEN** there is no verdict and the reason says that the ICC profile is not whole

#### Scenario: A profile in one field

- **WHEN** each packet of a Motion JPEG video holds two fields and the profile stands in one of them
- **THEN** there is no verdict and the reason says that the pictures do not all hold the same ICC profile

#### Scenario: Two statements of the colours

- **WHEN** a JPEG 2000 picture holds a profile and another colour specification box, or the track and the pictures hold
  profiles with different colours
- **THEN** there is no verdict and the reason names the ICC profile
