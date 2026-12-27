## MODIFIED Requirements

### Requirement: The caption of the marked picture

The caption of a marked picture SHALL say what white means, and give the time of the frame, the
number of pixels over the limit, their share of the frame and the fewest transitions each has. It
SHALL be the picture's text alternative too. When the caller gives two flash areas, that of the check and that of
the second count, the caption SHALL give both in this order, and then the number of white pixels.

#### Scenario: A luminance failure

- **WHEN** the caller passes a marked picture for a luminance failure
- **THEN** its caption names the pixels over the limit in white and counts luminance transitions

#### Scenario: Two counts that differ

- **WHEN** the caller gives 524,734 pixels of the check and 522,119 of the second count, measured on the whole
  frame of 1920 by 1080 pixels
- **THEN** the caption gives the 524,734 pixels, then the 522,119 pixels, and says how many pixels are white and that
  they are 25.1% of the frame

#### Scenario: Two counts as large that differ

- **WHEN** the caller gives two counts of 8,000 pixels each
- **THEN** the caption says that the second count found as many pixels, and that they may not all be the same

#### Scenario: More white pixels than the second count

- **WHEN** the caller gives 6,480 pixels of the second count, measured on the whole frame, and 12,312 white ones
- **THEN** the caption says that the second count found the white pixels in its two ways of counting

#### Scenario: Two counts in a window

- **WHEN** the caller gives two counts of the window that holds the most pixels
- **THEN** the caption says that both are of that window, and that the white pixels are of the whole frame
