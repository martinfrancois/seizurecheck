# decoding Specification Delta

## ADDED Requirements

### Requirement: Pictures of several shapes

The decoder SHALL find the sizes of the pictures of a file. Where the caller gives a frame size and says how
pictures of another shape fill it, the decoder SHALL either make each picture as large as the frame holds with
black beside it, or stretch it to fill the frame. Both SHALL repeat whole columns and rows, and SHALL yield the
same frames at the same times. The record is ADR 0613.

#### Scenario: Pictures with black beside them

- **WHEN** four pictures of 64 by 48 pixels and four of 96 by 64 are fitted into frames of 113 by 64
- **THEN** eight frames are yielded, with pictures 85 and 96 pixels wide in the middle, and black beside them

#### Scenario: Stretched pictures

- **WHEN** the same pictures are stretched to frames of 113 by 64
- **THEN** the same eight frames are yielded at the same times, and each picture fills its frame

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

#### Scenario: Another reason to refuse the file where the shape changes

- **WHEN** the shape changes in a video without colour tags that goes from 720 to 48 lines, or after pictures of
  the first size that are interlaced or state in their headers that their pixels are not square
- **THEN** the error names that reason and not the shape
