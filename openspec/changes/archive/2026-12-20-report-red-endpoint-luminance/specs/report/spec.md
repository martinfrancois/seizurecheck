## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `1.2`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

#### Scenario: H.264 sequence timing in a transport stream

- **WHEN** a report describes fields measured at the rate in the H.264 video usability
  information
- **THEN** the JSON interval origin is `h264-vui`
- **AND** the HTML report names the H.264 sequence timing

## ADDED Requirements

### Requirement: A red flash failure describes the light at both endpoints

The HTML and JSON reports SHALL give both endpoint luminances in cd/m² for a red
flash failure with an identified pair. Otherwise they SHALL say why no pair is given.
The JSON field `red_transition` SHALL appear only for red flash failures.

#### Scenario: One unit above black

- **WHEN** one endpoint has a luminance of 1/65536 cd/m²
- **THEN** the JSON report gives 0.0000152587890625 cd/m² and HTML distinguishes it from zero

#### Scenario: No single pair

- **WHEN** only the gradual count fails at the start, sampled transitions disagree,
  the WCAG exemption for two small bursts just ended, an ISO count fell below the upper bound
  through expiry or a requested range may have cut off the start
- **THEN** the reports describe the limitation without giving a guessed luminance
