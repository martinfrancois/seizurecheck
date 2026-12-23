## RENAMED Requirements

- FROM: `### Requirement: A still frame for each failure`
- TO: `### Requirement: The first and the last frame of each failure`

## MODIFIED Requirements

### Requirement: The first and the last frame of each failure

The HTML report SHALL hold, for each failure, a still frame of the failure's first frame and,
when its last frame is another frame, a still frame of its last frame after it: the frame at the
failure's end time. Both SHALL have the same area outlined and SHALL be scaled down to at most
960 pixels wide where the video is wider. The analysis SHALL keep the first and the last frame of a
flash failure while it reads the file, within the limit on kept pictures, and only when an HTML
report is written.

#### Scenario: A still for a failure

- **WHEN** a 1920 by 1080 video fails one rule set with one failure of more than one frame and
  `--html` is given
- **THEN** the HTML report holds two still frames of 960 by 540 pixels, each with the flash area
  outlined

#### Scenario: A failure longer than a second

- **WHEN** a user checks with `--html` an animated PNG at 20 frames per second whose square over
  42% of the frame flashes for two seconds and then rests, and ITU-R BT.1702-3 reports a failure
  from 0.35 s to 2.65 s
- **THEN** the failure shows the frame at 0.35 s, captioned "First frame at 0:00.35, flash area
  outlined", and after it the frame at 2.65 s, captioned "Last frame at 0:02.65, flash area
  outlined"

#### Scenario: A failure of one frame

- **WHEN** a failure starts and ends at the same frame
- **THEN** the command asks for one still frame of it

#### Scenario: The last frame of a flash failure needs no second reading

- **WHEN** the frames of a video are analysed with pictures wanted, and flash failures end inside
  the video and at its last frame
- **THEN** the analysis hands out the first and the last frame of each of them

## ADDED Requirements

### Requirement: Marked pictures of the first failures

With an HTML report, the command SHALL count the frames before a failure a second time and mark the
pixels over the limit at the failure's first frame, for the first three failures of each rule set
that are counted for each pixel. Without an HTML report, or without a failure to mark, it SHALL
count no frame a second time. No verdict SHALL depend on the second count.

#### Scenario: The pixels of a flashing square

- **WHEN** a user checks with `--html` a video whose square over 42% of the frame flashes on a
  ground at rest, and a rule set reports a failure
- **THEN** the marked picture is white in the square and dark grey elsewhere
- **AND** its caption gives the number of pixels of the square

### Requirement: The second count must agree with the first

The command SHALL use the second count only when its flash area, as the failure reports
it, and the rectangle around that area equal those the analysis recorded for the failure's first
frame. Where the area limit is measured in a window, that area is the one in the window that holds
the most pixels.

#### Scenario: A count that needs earlier frames

- **WHEN** the second count finds another flash area at the failure's first frame than the analysis
- **THEN** the report marks no pixels and says that the frames could not be counted a second time
  with the same result

### Requirement: The second count starts with the frame on screen

The second count SHALL start with the frame on screen at the time it looks back to, however long
before that time the frame came on.

#### Scenario: A picture held before the flashes

- **WHEN** a picture stays on screen for ten seconds and a square of it then flashes eight times in a
  second
- **THEN** the marked picture of the failure is white in the square

### Requirement: Failures without marks have a reason

The command SHALL pass a reason for every failure it does not mark: scene changes, a flash that
moves, a pattern, a synchronized red flash, a failure found in the fields, a file measured on
several displays, or a failure after the first three.

#### Scenario: More failures than are marked

- **WHEN** a rule set reports four flash failures that are counted for each pixel
- **THEN** the first three have a marked picture
- **AND** the fourth says that seizurecheck marks the first 3 failures of each rule set

#### Scenario: A video that is cut too often

- **WHEN** a rule set reports a failure for scene changes
- **THEN** that failure says that scene changes are counted over the whole picture
