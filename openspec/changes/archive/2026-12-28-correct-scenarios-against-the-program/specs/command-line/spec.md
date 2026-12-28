## RENAMED Requirements

- FROM: `### Requirement: The summary says which pictures were dropped inside an HEVC video`
- TO: `### Requirement: The summary says which pictures were dropped inside an HEVC or VVC video`

## MODIFIED Requirements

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

- **WHEN** the same video is checked with `--from 4.85 --to 8`
- **THEN** the exit code is 0

#### Scenario: A range that ends on the frame before a failure

- **WHEN** the same video is checked with `--from 2` and `--to` at the start of the frame before
  its first failing frame
- **THEN** the exit code is 0
- **AND** with `--to` at the start of the first failing frame the exit code is 1

#### Scenario: A range that ends where the file ends

- **WHEN** a user checks an 11 s video with `--to 11`
- **THEN** the exit code is 0 or 1 and the JSON report's `time_range.to` is 11 s
