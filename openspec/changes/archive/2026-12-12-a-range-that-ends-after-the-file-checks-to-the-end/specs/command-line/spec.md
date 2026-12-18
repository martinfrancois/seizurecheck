## MODIFIED Requirements

### Requirement: A time range of the file

The command SHALL take `--from TIME` and `--to TIME` and then check only the frames whose time,
counted from the first frame of the file, is at least `--from` and at most `--to`. Without
`--from` the range SHALL start at the first frame, without `--to` it SHALL run to the end of the
file, and without either the command SHALL check the whole file. A `--to` after the end of the
file SHALL check to the end of the file.

#### Scenario: A range without an end

- **WHEN** a user checks a video with `--from 4.7`
- **THEN** the JSON report's `time_range.to` is the length of the video

#### Scenario: A range that ends after the file

- **WHEN** a user checks an 11 s video with `--from 4.7 --to 20`
- **THEN** the exit code is 0 or 1 and the failures are those of `--from 4.7`
- **AND** the JSON report's `time_range.to` is 11 s, the length of the video
- **AND** the summary says that the range ends where the file ends

### Requirement: A verdict for a time range says so

When the command checks a time range, the summary SHALL follow its first line with a value
labelled "Checked" that names the range, says where the check began to read, and says that the
verdicts say nothing about the rest of the file and that a check of the whole file can differ in
the range. When the range ends after the end of the file, the value SHALL say that the range ends
where the file ends.

#### Scenario: The first line of the summary

- **WHEN** a user checks a video with `--to 2.5`
- **THEN** the first line gives the answer and the exit code, and the value labelled "Checked" on
  the lines after it is "0:00.00–0:02.50 only, read from 0:00.00; the verdicts say nothing about
  the rest of the file, and a check of the whole file can differ in this range"

#### Scenario: A range that ends after the file in the summary

- **WHEN** a user checks a video with `--to` after its end
- **THEN** the value labelled "Checked" says that the range ends where the file ends

### Requirement: A time range the file does not have gets no verdict

The command SHALL exit with code 2, print nothing to standard output, write no report and say
why on standard error when a TIME can't be read, when the range ends where it starts or before,
when it starts at or after the end of the file, or when no frame starts in it.

#### Scenario: An empty or reversed range

- **WHEN** a user checks a video with `--from 3 --to 0:03.0` or with `--from 3 --to 2.9`
- **THEN** the exit code is 2
- **AND** standard error says that the time range ends where it starts, or before it starts

#### Scenario: A range past the end of the file

- **WHEN** a user checks a video with `--from` at or after its end
- **THEN** the exit code is 2
- **AND** standard error says where the time range starts and where the file ends

#### Scenario: A range in which no frame starts

- **WHEN** a user checks a video at 20 frames per second with `--from 1.01 --to 1.04`
- **THEN** the exit code is 2
- **AND** standard error says that no frame of the video starts inside the time range

#### Scenario: A range in which a field starts and no frame does

- **WHEN** a user checks a top-field-first video at 25 frames per second, which the field model
  admits, with `--from 0.14 --to 0.15`
- **THEN** the exit code is 2, though the bottom field of the frame from 0.12 s starts at 0.14 s

#### Scenario: A range after the field model stopped

- **GIVEN** an interlaced file whose field model stopped at 0.72 s
- **WHEN** a user checks it with `--from 0.80 --to 0.96`
- **THEN** the frames of the range give the verdict
- **AND** "Note" says that the fields were not measured, because the model stopped before the
  time range

#### Scenario: A time that can't be read

- **WHEN** a user checks a video with `--from 1:5`
- **THEN** the exit code is 2
- **AND** standard error says that `1:5` is not a time, naming seconds, minutes and seconds, and
  hours, minutes and seconds
