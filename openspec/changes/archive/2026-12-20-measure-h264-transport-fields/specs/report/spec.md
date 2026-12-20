## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `1.1`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

#### Scenario: H.264 sequence timing in a transport stream

- **WHEN** a report describes fields measured at the rate in the H.264 video usability
  information
- **THEN** the JSON interval origin is `h264-vui`
- **AND** the HTML report names the H.264 sequence timing

### Requirement: The report says where the fields stopped

Where the field model stopped before the end of a file after it measured fields of the checked
range, the report SHALL give the time and the reason, keep the failures the fields found before
that time and hold none after it. Where it stopped before the range, no field is measured and
the summary says why. Refer to
ADR 0364 (`docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md`).

#### Scenario: A picture without a timestamp part way through

- **GIVEN** an MPEG-2 transport stream the model admits whose 20th picture has no timestamp
- **WHEN** the command writes its reports
- **THEN** the JSON report gives the stop at 18/25 s with the model's reason
- **AND** the HTML report says the fields were measured up to 0:00.72 only

#### Scenario: An H.264 picture without a PES time

- **GIVEN** an H.264 transport stream with 19 consecutive 25 Hz frames in display order
  followed by a frame without a PES time
- **WHEN** the command checks it with one thread and with twenty threads
- **THEN** both reports count 38 fields and give the stop at 19/25 s
- **AND** both keep the failures detected in those fields

#### Scenario: A field failure after the stop

- **WHEN** a report holds a field failure whose last sample is after the time the fields stopped
- **THEN** the report is refused as inconsistent
