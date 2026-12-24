## ADDED Requirements

### Requirement: The summary says that a cut last picture was left out

When the decoder left out the last picture of an MPEG video because the file holds only part of it, the summary
SHALL give under its first line a value labelled "Left out" that says so, that a player may show that part, and that
the verdicts say nothing about it. Refer to ADR 0630.

#### Scenario: A recording that stops inside a picture

- **WHEN** a user checks an MPEG-2 recording that is cut inside its last picture
- **THEN** a value labelled "Left out" starts with "the last picture of the video"

#### Scenario: A video that ends with a whole picture

- **WHEN** a user checks a video whose last picture is whole
- **THEN** the summary has no such line

## MODIFIED Requirements

### Requirement: A verdict for a time range says so

When the command checks a time range, the summary SHALL follow its first line with a value
labelled "Checked" that names the range, says where the check began to read, and says that the
verdicts say nothing about the rest of the file and that a check of the whole file can differ in
the range. When the range runs to the end of the file or past it, the value SHALL say that the range
ends where the file ends, or for an animated image where the loop ends.

#### Scenario: The first line of the summary

- **WHEN** a user checks a video with `--to 2.5`
- **THEN** the first line gives the answer and the exit code, and the value labelled "Checked" on
  the lines after it is "0:00.00–0:02.50 only, read from 0:00.00; the verdicts say nothing about
  the rest of the file, and a check of the whole file can differ in this range"

#### Scenario: A range that ends after the file in the summary

- **WHEN** a user checks a video with `--to` at or after its end, or without `--to`
- **THEN** the value labelled "Checked" says that the range ends where the file ends

#### Scenario: A range that ends after the loop of an animated image

- **WHEN** a user checks an animated image of 6 s with `--from 4.7 --to 20`
- **THEN** the value labelled "Checked" starts with "0:04.70–0:11.00 only, where the loop ends"
