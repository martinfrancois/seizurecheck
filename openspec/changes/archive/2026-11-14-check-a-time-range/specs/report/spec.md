# Spec Delta

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `2.0`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

## ADDED Requirements

### Requirement: A report says which time range it covers

The JSON report SHALL hold `time_range`: null when its verdicts cover the whole file, otherwise
`from` and `to` of the range and the margins read before and after it. `video.duration` SHALL be
null when decoding stopped after the range, before the end of the file.

#### Scenario: A report of a time range

- **WHEN** a report covers the time range from 1 s to 7 s, read from 1.066 s before it
- **THEN** its `time_range` holds `from` 1 s, `to` 7 s, `margin_before` 1.066 s and
  `margin_after` 0 s

#### Scenario: A report of the whole file

- **WHEN** a report covers the whole file
- **THEN** its `time_range` is null

### Requirement: The HTML report of a time range

The HTML report of a time range SHALL say near its top that only part of the file was checked,
from when to when and as if the file began `margin_before` before `from`, that each verdict
covers this time range only, and that a check of the whole file can give another result there. It
SHALL list the range and its margins among its facts. The HTML report of the whole file SHALL say
nothing about a time range.

#### Scenario: The note near the top

- **WHEN** an HTML report covers the time range from 1 s to 7 s
- **THEN** it says "Only part of the file was checked: from 0:01.00 to 0:07.00"

### Requirement: Nothing outside the time range

A report SHALL refuse a time range that a failure, a warning or a stretch of the count reaches
outside, and a time range that does not end after it starts.

#### Scenario: A failure before the range

- **WHEN** a report with a failure from 2.23 s is given the time range from 3 s
- **THEN** the report is refused and names the rule set of the failure
