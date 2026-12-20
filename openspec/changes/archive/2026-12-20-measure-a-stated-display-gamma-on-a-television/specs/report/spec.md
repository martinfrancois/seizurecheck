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

### Requirement: The photometric model of a verdict

Each rule set's entry SHALL name the photometric model its verdict measured the video with: the
curve from code values to light and the white or peak of that curve in cd/m2. For a file measured
on several displays it is the display the file states, and the entry SHALL list the others. The
HTML report SHALL show them with the verdict.

#### Scenario: SDR video under ITU-R BT.1702-3

- **WHEN** an SDR video is analysed under ITU-R BT.1702-3
- **THEN** the entry names the BT.1886 curve with white at 200 cd/m2

#### Scenario: A stated display gamma of 2.2

- **WHEN** a file that states a display gamma of 2.2 is analysed
- **THEN** the entries of ITU-R, WCAG, the Trace proposal and NHK/JBA name the curve `gamma22`
  with white at 200 cd/m2, which the HTML report shows as a display with a gamma of 2.2
- **AND** they list the BT.1886 curve in `also_measured_with`
- **AND** the entries of Ofcom and ISO 9241-391 name Ofcom's voltage table with white at
  200 cd/m2 and list no other display

#### Scenario: A stated display gamma of 2.8

- **WHEN** a file that states a display gamma of 2.8 is analysed
- **THEN** the entries of ITU-R, WCAG, the Trace proposal and NHK/JBA name the curve `gamma28`
  with white at 200 cd/m2 and list the BT.1886 curve in `also_measured_with`

#### Scenario: PQ content

- **WHEN** PQ content is analysed under any rule set
- **THEN** the entry names the PQ curve with its peak at 10,000 cd/m2

## ADDED Requirements

### Requirement: Each failure names the display it was measured on

In an entry that lists another display in `also_measured_with`, every failure and every warning
SHALL name the display it was measured on: the JSON report as `measured_with`, the HTML report in
a sentence under the failure or at the end of the warning. An entry measured on one display SHALL
name none, and its JSON SHALL hold neither `also_measured_with` nor `measured_with`. The JSON
schema version is 1.1. This is recorded in ADR 0433.

#### Scenario: A failure on each display

- **GIVEN** a rule set whose result on the stated display and whose result on the BT.1886 display
  each hold a failure
- **WHEN** the two are combined
- **THEN** the rule set fails with both failures, the stated display's first, each naming its
  display

#### Scenario: A failure without its display

- **WHEN** an entry that lists another display holds a failure that names no display, or one
  that names a display the entry does not list
- **THEN** the report is refused as inconsistent

#### Scenario: The fields of a file measured on two displays

- **WHEN** an interlaced file whose frames were measured on two displays has its fields measured
  on one of them
- **THEN** each failure of the fields names that display

#### Scenario: Fields measured on a display the frames were not measured on

- **WHEN** the fields of a rule set were measured on a display its frames do not list
- **THEN** the two results do not combine
