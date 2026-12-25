## MODIFIED Requirements

### Requirement: Input the analysis refuses

The analysis core SHALL refuse a format of 2^32 pixels or more for a rule set that measures
windows. It SHALL refuse a frame whose format differs from the analysis's, whose time base
differs from the first frame's, or whose timestamp is not after the one before. A refused frame
SHALL change nothing, and its message SHALL count the frames from 1. A video without frames SHALL
get no verdict. It SHALL refuse content in cinema-white P3 primaries with HLG (ADR 0278).

#### Scenario: PQ content

- **WHEN** an analysis is set up for content with the PQ transfer function, or with HLG in primaries
  other than cinema-white P3
- **THEN** it is set up, and every selected rule set gets a verdict

#### Scenario: HLG content in cinema-white P3 primaries

- **WHEN** an analysis is set up for content in cinema-white P3 primaries with the HLG transfer
  function
- **THEN** it is refused with an error that names the two, because no display model exists for them

#### Scenario: A timestamp that does not rise

- **WHEN** a frame has the timestamp of the frame before
- **THEN** the frame is refused, and the analysis goes on with the next valid frame

#### Scenario: The number of a refused frame

- **WHEN** the second frame of a video is refused because its timestamp does not rise
- **THEN** the message names frame 2

#### Scenario: No frames

- **WHEN** an analysis ends before any frame was given
- **THEN** it returns an error and no verdict

#### Scenario: A frame of 65,536 by 65,536 pixels

- **WHEN** an analysis against WCAG 2.3.1 or the Trace Center 2024 proposal is set up for frames
  of 65,536 by 65,536 pixels
- **THEN** it is refused as too large

### Requirement: Red flashes are counted apart from luminance flashes

Red transitions and luminance transitions SHALL each form their own runs and be counted on their
own, against the same transition limit, in the same half-open second, with the same merge
interval, the same admission rule, and the same area limit in the same window. The transitions
of the two kinds SHALL never add up to one count or to one area. This is an interpretation,
recorded in ADR 0048.

#### Scenario: A red flash without a luminance change

- **WHEN** a frame flashes seven times within one second between grey 127, 42.45 cd/m2, and the
  red primary, 42.52 cd/m2
- **THEN** every rule set fails with red flash failures only

#### Scenario: A luminance flash without red

- **WHEN** a frame flashes seven times within one second between black and white
- **THEN** every rule set fails with luminance flash failures only

#### Scenario: Both at once

- **WHEN** a frame flashes seven times within one second between black and the red primary, or
  between white and the red primary
- **THEN** every rule set fails with a luminance flash failure and a red flash failure

#### Scenario: Three flashes of each kind within one second

- **WHEN** a grey frame has three flashes to white and three flashes to the red primary within
  one second
- **THEN** every rule set passes, with six transitions of each kind
- **AND** a fourth flash to red fails for red alone, and a fourth flash to white for luminance
  alone

#### Scenario: Transitions in one direction only

- **WHEN** the frames of a video at 30 frames per second repeat (25, 134, 134), the red primary and two
  frames of (204, 78, 78), so that (25, 134, 134) comes back 66.7 ms after the first frame that shows
  a change from the red
- **THEN** only the changes into red are transitions under the Trace Center 2024 proposal, they form
  one run, and the proposal passes
- **AND** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and WCAG 2.3.1 also count the changes out of red,
  between turning points of the red share, and fail

#### Scenario: A luminance area and a red area in step

- **WHEN** 21,632 pixels of a 1920 by 1080 frame change between black and white and 21,632
  pixels next to them between grey 127 and the red primary, in the same frames, seven times
  within one second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal pass, because neither kind fills a
  quarter of a window
- **AND** with both areas changing between black and the red primary, both fail with a luminance
  flash failure and a red flash failure
