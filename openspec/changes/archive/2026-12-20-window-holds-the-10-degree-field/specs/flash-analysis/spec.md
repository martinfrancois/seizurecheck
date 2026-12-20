## MODIFIED Requirements

### Requirement: A failure says where its area was measured

Where the area limit is measured in a window, the area of a failure SHALL be the most pixels of
the flash area that one window holds, the region SHALL be the window's field, and the failure SHALL
name the first window in row order that holds that many. Where the area limit applies to each
transition, the area SHALL be every pixel over the count, and the failure SHALL name no window.
This holds for failures of both kinds.

#### Scenario: A failure in a window

- **WHEN** a block of 64 rows of 341 pixels and one pixel more, from column 700 and row 500 of a
  1920 by 1080 frame, changes at each of the frames 2 to 8 of a video at 30 frames per second
- **THEN** WCAG 2.3.1 has one failure from frame 8 to frame 31 with an area of 21,825 of 87,296
  pixels
- **AND** it names the window of columns 700 to 1040 and rows 309 to 564

#### Scenario: A failure of a rule set that tests each transition

- **WHEN** a block of 104 rows of 416 pixels changes at each of the frames 2 to 8
- **THEN** the Trace Center 2024 proposal has one failure from frame 8 to frame 31 with an area
  of 43,264 pixels, a region of 173,056 pixels and no window

#### Scenario: Red flash failures

- **WHEN** the two blocks change between grey 127 and the red primary
- **THEN** the failures are red flash failures with the same frames, areas, regions and windows

### Requirement: A red failure of both red tests is one failure

A red failure that both red tests find SHALL be one span that holds the frames of both, with the
larger of the two flash areas and the rectangle around both. Where the two areas are equal, it
SHALL name the first window in row order. Under the Trace Center 2024 proposal its focus SHALL
be that of the test whose failure begins first and, where both begin at one frame, the focus
that holds more pixels over the limit, then the first in row order. This is recorded in ADR 0334.

#### Scenario: A Trace focus where both tests begin at one frame

- **WHEN** on a 192 by 108 frame of 10-bit narrow-range PQ content in BT.2020 primaries at 30
  frames per second, 441 pixels in columns 10 through 30 and rows 10 through 30 change between
  (544, 457, 311) and (600, 300, 300), which the own test alone counts, and 484 pixels in
  columns 130 through 151 and rows 60 through 81 between (64, 64, 748) and (544, 457, 311),
  which the BT.709 test alone counts, both at each of the frames 2 to 8
- **THEN** the Trace Center 2024 proposal has one red failure from frame 8 with an area of 484
  pixels, and its focus starts at column 110, row 40
- **AND** with the first block changing at each of the frames 1 to 7, the failure begins at
  frame 7 and its focus starts at column 0, row 0

#### Scenario: Two windows with the same area under WCAG

- **WHEN** on such a frame two blocks of 20 by 15 pixels in rows 30 through 44 change at each of
  the frames 2 to 8, the one from column 130 between (544, 457, 311) and (600, 300, 300) and the
  one from column 10 between (64, 64, 748) and (544, 457, 311)
- **THEN** WCAG 2.3.1 has one red failure with an area of 300 pixels that names the window of
  columns 0 to 34 and rows 19 to 44
