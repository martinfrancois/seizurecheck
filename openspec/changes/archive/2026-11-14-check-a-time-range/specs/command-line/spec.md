# Spec Delta

## ADDED Requirements

### Requirement: A time range of the file

The command SHALL take `--from TIME` and `--to TIME` and then check only the frames whose time,
counted from the first frame of the file, is at least `--from` and at most `--to`. Without
`--from` the range SHALL start at the first frame, without `--to` it SHALL run to the end of the
file, and without either the command SHALL check the whole file.

#### Scenario: A range without an end

- **WHEN** a user checks a video with `--from 4.7`
- **THEN** the JSON report's `time_range.to` is the length of the video

### Requirement: Times of a time range

TIME SHALL be seconds with an optional fraction, such as `90.5`, minutes and seconds, such as
`1:30.5`, or hours, minutes and seconds, such as `1:01:30`, and SHALL be read exactly, without
rounding.

#### Scenario: Minutes and seconds

- **WHEN** a user gives `--to 0:05`
- **THEN** the range ends at 5 s

### Requirement: Failures in a time range

The command SHALL report a failure on the frames of the time range only. The result SHALL be the
result of a video that holds only the frames the check read, from the frame on screen when the
margin before the range begins to the end of the margin after it, with the times and positions of
the file.

#### Scenario: A range around a failure

- **WHEN** a video flashes from 3 s to 4 s and a user checks it with `--from 2 --to 0:05`
- **THEN** the exit code is 1
- **AND** the JSON report holds the failures that a check of the whole file reports there

#### Scenario: A failure that starts before the range

- **WHEN** a video flashes from 3 s to 4 s and a user checks it with `--from 3.5 --to 4.5`
- **THEN** the failure is reported from 3.5 s

#### Scenario: A range after the flashing

- **WHEN** the same video is checked with `--from 4.7 --to 8`
- **THEN** the exit code is 0

#### Scenario: A range that ends on the frame before a failure

- **WHEN** the same video is checked with `--from 2` and `--to` at the start of the frame before
  its first failing frame
- **THEN** the exit code is 0
- **AND** with `--to` at the start of the first failing frame the exit code is 1

#### Scenario: A range that ends where the file ends

- **WHEN** a user checks an 11 s video with `--to 11`
- **THEN** the exit code is 0 or 1 and the JSON report's `time_range.to` is 11 s

### Requirement: A verdict for a time range says so

When the command checks a time range, the summary SHALL start with a line that names the range
and where the check began to read, and says that each verdict covers this time range only, says
nothing about the rest of the file, and can differ from what a check of the whole file finds in
the range.

#### Scenario: The first line of the summary

- **WHEN** a user checks a video with `--to 2.5`
- **THEN** the first line of standard output is "Only part of the file was checked: from 0:00.00
  to 0:02.50, as if the file began at 0:00.00. Each verdict covers this time range only. It says
  nothing about the rest of the file, and a check of the whole file can give another result in
  this time range."

### Requirement: A time range the file does not have gets no verdict

The command SHALL exit with code 2, print nothing to standard output, write no report and say
why on standard error when a TIME can't be read, when the range ends where it starts or before,
when it starts at or after the end of the file, when it ends after the end of the file, or when
no frame starts in it.

#### Scenario: An empty or reversed range

- **WHEN** a user checks a video with `--from 3 --to 0:03.0` or with `--from 3 --to 2.9`
- **THEN** the exit code is 2
- **AND** standard error says that the time range ends where it starts, or before it starts

#### Scenario: A range past the end of the file

- **WHEN** a user checks a video with `--to` one second after its end
- **THEN** the exit code is 2
- **AND** standard error says where the time range ends and where the file ends

#### Scenario: A range in which no frame starts

- **WHEN** a user checks a video at 20 frames per second with `--from 1.01 --to 1.04`
- **THEN** the exit code is 2
- **AND** standard error says that no frame of the video starts inside the time range

#### Scenario: A time that can't be read

- **WHEN** a user checks a video with `--from 1:5`
- **THEN** the exit code is 2
- **AND** standard error says that `1:5` is not a time

### Requirement: Damage after a time range

With a time range, the command SHALL NOT read the frames after the margin after the range, so
damage there SHALL NOT take the verdict away.

#### Scenario: A file damaged after the range

- **WHEN** a user checks with `--to 2` a 6 s animated PNG whose last frame is damaged
- **THEN** the exit code is 0, where a check of the whole file gets code 2

## MODIFIED Requirements

### Requirement: No verdict for a file not analysed in full

When the command could not analyse every frame of the file, or of the time range and its margins
when the user gave one, or could not finish what the user asked for, it SHALL exit with code 2,
print nothing to standard output, write no report, and say on standard error what was wrong and
that there is no verdict. Among these cases are a damaged file, also when earlier frames were
analysed, a file with fewer than two frames, an output that cannot be written, and an internal
error.

#### Scenario: A missing file

- **WHEN** a user runs `seizurecheck missing.mp4` and the file does not exist
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error names the file and says there is no verdict

#### Scenario: A file that is not a video

- **WHEN** a user checks a text file
- **THEN** the exit code is 2

#### Scenario: A file damaged near its end

- **WHEN** a user checks an MP4 file cut short inside its last frame
- **THEN** the exit code is 2
- **AND** standard output is empty

#### Scenario: A still image

- **WHEN** a user checks a PNG file with one picture
- **THEN** the exit code is 2
- **AND** standard error says that a still image gets no verdict

#### Scenario: A report that cannot be written

- **WHEN** a user runs `seizurecheck --json /nonexistent/report.json video.mp4`
- **THEN** the exit code is 2
- **AND** standard output is empty
