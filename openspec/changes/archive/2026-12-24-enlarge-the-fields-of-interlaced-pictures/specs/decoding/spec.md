## MODIFIED Requirements

### Requirement: Pictures of another size

The decoder SHALL bring a picture that is smaller than its frames and has their shape, up to 1 part in 100,
to their size in one step, by repeating whole columns and rows. At a larger one it SHALL end with an error
that names the size in square pixels, and it SHALL read a file at a size it is given. Unless told how pictures of
another shape fill the frames, it SHALL end at any other change of the size. The record is ADR 0563.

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
- **THEN** a second reading at the larger size yields every frame, enlarged as a progressive one is

#### Scenario: A video without colour tags goes from SD to HD

- **WHEN** a video without colour tags goes from 480 to 720 lines
- **THEN** a reading at 720 lines gives every frame in the colours of the first pictures, and names the parts
  read as BT.601 and as BT.709

#### Scenario: An ICC profile beside pictures that go from SD to HD

- **WHEN** a MOV video without colour tags has a Display P3 profile, and its pictures grow from 480 to 720 lines
- **THEN** both parts have the primaries and the transfer function of the profile, and each has the matrix its
  height decides

#### Scenario: A later picture states pixels that are not square

- **WHEN** larger JPEG pictures state in their headers that their pixels are not square
- **THEN** decoding ends with an error that says so

#### Scenario: A reason to refuse the file comes before the size changes

- **WHEN** eight pictures of one size, of which the last four have another pixel shape than the first four,
  come before smaller ones
- **THEN** eight frames are yielded and then an error that says why

#### Scenario: Another reason to refuse the file where the shape changes

- **WHEN** the shape changes after pictures of the first size that state in their headers that their pixels are
  not square
- **THEN** the error names that reason and not the shape

### Requirement: Pictures in other colours

The decoder SHALL give every frame in the colours of the first picture, or in ones the caller names. It SHALL
convert a picture stored in others, keep the light of each pixel, and name the parts of the video. It SHALL end
with an error where the transfer function changes, the primaries change outside SDR video, the matrix cannot be
converted, or the tags change in another codec than H.264, HEVC, AV1 and MPEG-4 Part 2. The record is ADR 0614.

#### Scenario: A video in two colour descriptions

- **WHEN** three pictures stored in BT.709 and three stored in BT.601 are read once in each of the two
- **THEN** each reading yields six frames at the same times, and the three stored in its description keep every
  sample

#### Scenario: A container that states the first colours

- **WHEN** a Matroska file states BT.709 for such an H.264 stream
- **THEN** three frames are yielded and then an error that the container and the stream describe the colours
  differently

#### Scenario: From SDR to HDR

- **WHEN** a video goes from BT.709 to BT.2020 with the PQ transfer function
- **THEN** decoding ends with an error that says the transfer function changes

#### Scenario: Interlaced video

- **WHEN** the colour tags of an interlaced video change
- **THEN** every frame is yielded in the colours of the first picture
