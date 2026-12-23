## ADDED Requirements

### Requirement: A picture size that changes partway

The command SHALL analyse a video whose picture size changes at the size of its largest picture that the
analysis reads. When a larger picture than the first comes, it SHALL look for the largest one and then start
the analysis again. Each verdict SHALL list the interpretation `pictures-of-another-size-enlarged` with the
number of enlarged frames, their time and the size.

#### Scenario: A flash that spans the change

- **WHEN** the whole picture changes between black and grey seven times in 0.7 s, and the picture size
  changes after the third time, in either direction
- **THEN** every rule set gives a fail
- **AND** each lists four enlarged frames and the size of 96 by 72 pixels

#### Scenario: A picture that grows twice

- **WHEN** a video goes from 64 by 48 to 96 by 72 and then to 128 by 96 pixels, four frames each
- **THEN** each rule set lists eight enlarged frames and the size of 128 by 96 pixels

#### Scenario: Fine stripes before a larger picture whose pixels are not square

- **WHEN** a second of columns one pixel wide, in 480 by 270 square pixels, comes before a second of grey
  pictures of 640 by 540 pixels of 3:2
- **THEN** ITU-R BT.1702-3 gives a fail for the pattern, as for the columns on their own

#### Scenario: A larger picture after the time range

- **WHEN** the range ends in the pictures of 96 by 72 pixels, and larger ones follow after its margin
- **THEN** the video is analysed at 96 by 72 pixels
