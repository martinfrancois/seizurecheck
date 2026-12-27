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

## ADDED Requirements

### Requirement: The frames kept while the file is read

When an HTML report is written, the analysis runs with pattern bounds, and the memory set aside for the
pictures is enough for one decoded picture, the analysis SHALL keep each first and last frame of a flash
failure that it knows while it reads the file. It knows some only afterwards: some of red flashes, and under
the Trace Center 2024 proposal most of those from 20 ms before the last frame on. Where the report needs
another frame, the command SHALL read it from the file again.

#### Scenario: The last frame of a flash failure needs no second reading

- **WHEN** the frames of a video are analysed under WCAG 2.3.1, Ofcom Annex 1 and ITU-R BT.1702-3 with pattern
  bounds, with pictures wanted and memory for them, and luminance flash failures end inside the video and at
  its last frame
- **THEN** the analysis hands out the first and the last frame of each of them

#### Scenario: A check without pattern bounds

- **WHEN** a user checks a file with `--html` on fewer than four threads, or under WCAG 2.3.1 alone, which has no
  rule for patterns, and finds a flash failure
- **THEN** the analysis keeps no frame of it, and the command reads its still frames from the file again

### Requirement: The memory of the kept pictures

While pictures kept for the HTML report wait in memory, they SHALL stay within the memory set aside for
them. Pictures that wait on the disk SHALL NOT count against it.

#### Scenario: More kept pictures than the memory set aside

- **WHEN** no folder takes a temporary file, and the pictures kept while the file is read need more memory
  than is set aside for them, and the memory has room for those the report needs once the file is read
- **THEN** the oldest are dropped and read from the file again after the analysis, and the HTML report is the
  same as with more memory
