## MODIFIED Requirements

### Requirement: A failure says where its area was measured

For either kind of flash, each window size SHALL use the position holding the most flash
pixels, first in row order on a tie. A failure measured in a window SHALL give that count,
the window and its 10 degree field's area in whole pixels as the region. Across sizes it SHALL
keep the largest share of a field. With a limit per transition it SHALL give all pixels over
the count and no window. Joined failures without a window SHALL keep the larger count.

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
