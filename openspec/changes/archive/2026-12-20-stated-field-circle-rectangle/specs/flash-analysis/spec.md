## MODIFIED Requirements

### Requirement: A failure says where its area was measured

Where the area limit is measured in a window, the area of a failure SHALL be the most pixels of
the flash area that one window holds, the largest share of a window where a stated screen adds
windows of other sizes, the region SHALL be that whole window, and the failure SHALL name the
first window in row order that holds that many. Where the area limit applies to each transition,
the area SHALL be every pixel over the count and name no window. This holds for both kinds.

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
