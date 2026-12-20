## MODIFIED Requirements

### Requirement: Times of a time range

TIME SHALL be seconds with an optional fraction, such as `90.5`, minutes and seconds, such as
`1:30.5`, or hours, minutes and seconds, such as `1:01:30`, and SHALL be read exactly, without
rounding. TIME SHALL also be a timecode, `hh:mm:ss:ff`, with `;` before the frames for drop
frame, counted from the file's start timecode, or a frame number such as `94f`, both counted at
the frame rate the file states, and SHALL take in each time the report gives that frame. Why:
ADR 0437.

#### Scenario: Minutes and seconds

- **WHEN** a user gives `--to 0:05`
- **THEN** the range ends at 5 s

#### Scenario: A timecode and a frame number

- **WHEN** a user checks a file at 25 frames per second whose start timecode is 10:00:00:00 with
  `--from 10:00:01:19`, or with `--from 44f`
- **THEN** the range starts with frame 44, at 1.75 s, a quarter of a frame before its slot at
  1.76 s, and both checks give the failures of `--from 1.76`

#### Scenario: A range to a frame number ends where the next frame begins

- **WHEN** a user checks a file at 30 frames per second stored in milliseconds with `--to 24f`
- **THEN** a frame stored at 825 ms, which the report gives frame 25, is not checked, while
  `--from 25f` checks it

### Requirement: The Video line of the summary

Below the rows of the rule sets, a footer line labelled "Video" SHALL give the frames measured,
the duration, the frame size, the frame rate, the scan, the codec, the container and, when the
file states one, the start timecode and where the file states it, in the words of the HTML
report.

#### Scenario: The line of an interlaced MXF file

- **WHEN** a user checks a file of 25 MPEG-2 frames in MXF at 25 frames per second, top field
  first, 100 by 64 pixels, whose material package starts at 00:00:00:00
- **THEN** the line labelled "Video" reads "25 frames over 0:01.00, 100×64, 25 fps, top field
  first, mpeg2video in mxf, timecode 00:00:00:00 in the container"

#### Scenario: The line of a time range

- **WHEN** a user checks an 11 s file with `--from 4.7 --to 20`
- **THEN** the line labelled "Video" gives the frames measured and "file 0:11.00 long"

## ADDED Requirements

### Requirement: The frames of each finding in the summary

Under each failure and warning the summary SHALL give its first and last frame and how many
frames it spans, after its first and last timecode when the file states a start timecode, such as
"timecode 10:00:01:19–10:00:02:24, frames 44–74 (31 frames)". Without a frame rate it SHALL give
neither.

#### Scenario: A failure in a file with a start timecode

- **WHEN** a user checks an MXF file at 25 frames per second whose start timecode is 10:00:00:00
- **THEN** the line under the first failure starts with "timecode 10:00:0" and gives its frames

#### Scenario: A file without a start timecode

- **WHEN** a user checks a Matroska file at 25 frames per second that states no timecode
- **THEN** the line under the first failure gives its frames and no timecode

### Requirement: A timecode or a frame number the file can't place gets no verdict

The command SHALL exit with code 2 and say why on standard error when `--from` or `--to` gives a
timecode or a frame number and the file states no frame rate, a timecode and the file states no
start timecode, or a timecode before the start timecode. It SHALL do the same after the analysis
when the frames do not keep the frame rate the file states.

#### Scenario: A timecode before the start

- **WHEN** a user checks a file whose start timecode is 10:00:00:00 with `--from 09:59:59:00`
- **THEN** the exit code is 2
- **AND** standard error says that the timecode lies before the timecode of the first frame

#### Scenario: A timecode in a file without one

- **WHEN** a user checks a file that states no timecode with `--from 00:00:01:00`
- **THEN** the exit code is 2
- **AND** standard error says that the file states no timecode for its first frame
