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
