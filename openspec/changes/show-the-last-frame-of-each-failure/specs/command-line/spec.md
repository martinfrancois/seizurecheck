## RENAMED Requirements

- FROM: `### Requirement: A still frame for each failure`
- TO: `### Requirement: The first and the last frame of each failure`

## MODIFIED Requirements

### Requirement: The first and the last frame of each failure

The HTML report SHALL hold, for each failure, a still frame of the failure's first frame and,
when its last frame is another frame, a still frame of its last frame after it: the frame at the
failure's end time. Both SHALL have the same area outlined and SHALL be scaled down to at most
960 pixels wide where the video is wider.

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
