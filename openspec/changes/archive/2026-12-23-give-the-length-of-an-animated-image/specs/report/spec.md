## ADDED Requirements

### Requirement: The lengths of an animated image

For an animated image analysed as a loop, `video.duration` SHALL be the length of its first pass,
with each frame as long as browsers show it, and `video.loop_duration` the time from the first frame
to the end of the last frame measured. Any other file SHALL have a null `video.loop_duration`. When
decoding stopped after a time range, `video.loop_duration` SHALL be null, and so SHALL
`video.duration` unless the first pass had ended. The HTML report SHALL give both. ADR 0491 records
why.

#### Scenario: A looping GIF of 3 s

- **WHEN** a user checks a looping GIF of 16 by 8 pixels and 3 s
- **THEN** `video.duration` is 3 s and `video.loop_duration` 8.6 s, where the last
  frame measured ends
- **AND** the HTML report says "16 x 8 pixels, 0:03.00 long, analysed as a loop to 0:08.60" and how
  many frames were measured

#### Scenario: A time range inside the first pass

- **WHEN** a user checks the same GIF with `--to 0.4`
- **THEN** `video.duration` and `video.loop_duration` are null

#### Scenario: A video file

- **WHEN** a user checks a MOV file
- **THEN** `video.loop_duration` is null

### Requirement: The pass of a time

Each time in the JSON report SHALL give `pass`: for a time in a loop whose first pass ended, the
number of the pass that holds it, counted from 1, and the time since that pass started as a number
and an exact fraction, otherwise null. The time at which one pass ends SHALL lie in the next. A
failure, a warning and a still frame past the first pass SHALL name the pass and the time in the file
in the HTML report.

#### Scenario: A failure in the second pass

- **WHEN** a looping GIF of 3 s fails from 3.3 s to 3.4 s
- **THEN** the failure's `start.pass` gives the number 2 and 0.3 s, and its `end.pass` the number 2
  and 0.4 s
- **AND** the HTML report's heading of the failure gives "0:03.30 (second pass, 0:00.30 of the file)"
  and "0:03.40 (second pass, 0:00.40 of the file)"

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `3.0`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

#### Scenario: H.264 sequence timing in a transport stream

- **WHEN** a report describes fields measured at the rate in the H.264 video usability
  information
- **THEN** the JSON interval origin is `h264-vui`
- **AND** the HTML report names the H.264 sequence timing
