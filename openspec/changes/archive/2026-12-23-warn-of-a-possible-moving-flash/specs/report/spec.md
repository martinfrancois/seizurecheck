# Spec Delta

## ADDED Requirements

### Requirement: A possible flash on a moving object says what seizurecheck can't judge

The JSON report SHALL give the warning kind `moving_flash`. The HTML report SHALL say that an
object may flash while it moves or lights in different places may flash in turn, that seizurecheck
can't judge which, that the verdict does not change, and that a video without the warning can still
hold such a flash. The summary SHALL name the warning and its area. The case SHALL stay in the
list of what is not checked.

#### Scenario: A flash on a moving object in every report

- **WHEN** a video with a patch over 30% of the frame that flashes while it moves is checked
- **THEN** the exit code is 0, each rule set has a warning of kind `moving_flash`, the HTML report
  says "Possible flash on a moving object" with its time span, and the summary says "possible flash
  on a moving object" with the area

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `2.1`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

#### Scenario: H.264 sequence timing in a transport stream

- **WHEN** a report describes fields measured at the rate in the H.264 video usability
  information
- **THEN** the JSON interval origin is `h264-vui`
- **AND** the HTML report names the H.264 sequence timing
