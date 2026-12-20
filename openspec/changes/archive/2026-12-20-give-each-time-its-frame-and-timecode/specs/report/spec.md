## ADDED Requirements

### Requirement: The frame number of a time

Each time in the JSON report SHALL give `frame`, its slot on the grid of `video.frame_rate`
counted from 0 at the first frame: the slot of the frame shown at the time, where a time up to
a quarter of a frame before a slot names that slot, and so a field names its frame. Without a frame
rate, `frame` SHALL be null. Why:
`docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.

#### Scenario: A failure in a file at 25 frames per second

- **WHEN** a user checks an MXF file at 25 frames per second whose frame flashes from 1 s on
- **THEN** the first failure's `start.frame` is the start of its time times 25

#### Scenario: A file without a constant frame rate

- **WHEN** a user checks a file whose `video.frame_rate` is null
- **THEN** every `frame` and every `timecode` in the report is null

### Requirement: The start timecode

`video.timecode` SHALL give the timecode the file states for its first frame, from the container
where it states one and else from the first frame of the video stream, with `source`, the frames
per second the timecode counts, or null when it counts in none at the frame rate, and whether it
is drop frame. It SHALL be null when the file states no timecode.

#### Scenario: An MXF file with a material package timecode

- **WHEN** a user checks an MXF file whose material package starts at 10:00:00:00 at 25 frames
  per second
- **THEN** `video.timecode` gives the start 10:00:00:00, the source `container`, 25 frames per
  second and no drop frame

#### Scenario: A transport stream with a group of pictures timecode

- **WHEN** a user checks an MPEG-2 transport stream that states 10:00:00:00 only in the group of
  pictures headers of its video
- **THEN** `video.timecode` gives the start 10:00:00:00 and the source `stream`

### Requirement: The timecode of a time

Each time with a `frame` SHALL give `timecode`, the label the start timecode counts to after that
many frames, when the start timecode counts at the frame rate: a whole rate, or 24, 30 or 60 for
23.976, 29.97 and 59.94 frames per second. Drop frame SHALL count only at 29.97 and 59.94 and
leave out the labels each minute but every tenth starts with. Otherwise `timecode` SHALL be null.

#### Scenario: A timecode at 25 frames per second

- **WHEN** a time of a file at 25 frames per second whose start timecode is 10:00:00:00 has the
  frame 94
- **THEN** its `timecode` is 10:00:03:19

#### Scenario: Drop frame at the turn of a minute

- **WHEN** a file at 29.97 frames per second states 00:00:59;00 in drop frame for its first frame
- **THEN** frame 30 has the timecode 00:01:00;02 and frame 53 the timecode 00:01:00;25

### Requirement: Times in the HTML report

The HTML report SHALL write the start and the end of each failure and warning and the time of
each still frame as the timecode, followed by the time and the frame number in brackets, such as
"10:00:03:19 (0:03.76, frame 94)", or as the time and the frame without a timecode. A failure's
heading SHALL give how many frames it spans. The "Format" line SHALL end with the start timecode
and where the file states it.

#### Scenario: A failure in a file with a start timecode

- **WHEN** a user checks an MXF file at 25 frames per second whose start timecode is 10:00:00:00
- **THEN** the heading of the first failure gives its start as a timecode from 10:00:00:00 with
  the time and the frame in brackets, and the frames it spans
