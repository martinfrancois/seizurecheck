## RENAMED Requirements

- FROM: `### Requirement: The second count must agree with the first`
- TO: `### Requirement: The second count must be close to the first`

## MODIFIED Requirements

### Requirement: The second count must be close to the first

The command SHALL mark the pixels of the second count only when it breaks the same limit at the failure's first
frame and is close to the analysis there. Its flash area SHALL differ by 2% or less, and each side of the
rectangle by 2% or less of the frame's side. When an area or a rectangle differs, the report SHALL give both flash
areas, that of the analysis first. The outline SHALL stay that of the analysis.

#### Scenario: A count just close enough

- **WHEN** the analysis counts 8,000 pixels at a failure's first frame and the second count 7,840
- **THEN** the marked picture shows the 7,840 pixels in white
- **AND** its caption gives both counts
- **AND** its outline is that of the still frames

#### Scenario: A count that needs earlier frames

- **WHEN** the analysis counts 8,000 pixels at a failure's first frame and the second count 7,839
- **THEN** the report marks no pixels, says that the frames could not be counted a second time with the same
  result, and gives both counts

#### Scenario: Another rectangle

- **WHEN** in a frame 1,000 pixels wide the rectangle of the second count ends 20 columns before that of the analysis
- **THEN** the report marks the pixels
- **AND** it marks none when the rectangle ends 21 columns before that of the analysis

## ADDED Requirements

### Requirement: The second count must hold the parts of both readings

Of the two largest readings, those of the second count SHALL be as close to those of the analysis as the flash area
must be, in either order. A missing one has 0 pixels. Or the smaller one SHALL have at least as many pixels as in the
analysis, while the marked pixels are within 2% of the largest reading. The rectangle of each of the two in the
analysis SHALL hold as many marked pixels as that reading, less 2% of the flash area. Otherwise the command SHALL
mark no pixels.

#### Scenario: A part of the picture is missing

- **WHEN** two parts of the picture break a limit at a failure's first frame, each under another reading of the
  rule set, and the second count finds only the larger part
- **THEN** the report marks no pixels, although the flash areas are as large

#### Scenario: A part of the picture is missing and another reading grew

- **WHEN** two parts of the picture break a limit at a failure's first frame, each under another reading of the
  rule set, and the second count finds only the larger part, under both readings
- **THEN** the report marks no pixels

#### Scenario: Another reading grew over the same pixels

- **WHEN** the flash areas are as large, and the second count finds more pixels than the analysis under the other
  reading, all of them within the flash area
- **THEN** the report marks the pixels, and the caption gives both counts

#### Scenario: Too few marked pixels where a reading was

- **WHEN** the analysis counts 8,000 pixels under one reading and 4,000 in another part of the picture under the
  other, and the rectangle of those 4,000 holds 3,840 marked pixels
- **THEN** the report marks the pixels
- **AND** it marks none when that rectangle holds 3,839 marked pixels

#### Scenario: Two readings change places

- **WHEN** the analysis counts 500 pixels on the left under one reading and 499 on the right under the other, and the
  second count 490 on the left and 499 on the right
- **THEN** the report marks the pixels
- **AND** it marks none when the second count finds 489 pixels on the left
