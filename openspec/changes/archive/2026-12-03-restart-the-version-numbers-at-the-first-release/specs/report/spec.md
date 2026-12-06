## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `1.0`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

### Requirement: The JSON report names the page of what a pass does not cover

The JSON report SHALL give the path of the page of what a pass does not cover, from the repository
root, in `what_a_pass_does_not_cover`, the same for every build. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: Any JSON report

- **WHEN** any JSON report is written
- **THEN** it gives `"what_a_pass_does_not_cover": "docs/what-a-pass-does-not-cover.md"`

### Requirement: A failure can name a display focus separately from its measured area

A failure SHALL have an optional `focus`, as a rectangle with `x`, `y`, `width`
and `height` in source-frame pixels. A reported Trace failure SHALL name its first-frame
display focus; other failures SHALL serialize null. This field SHALL NOT replace or alter
`area.region`, the measured area or its limit.

#### Scenario: Trace JSON and HTML agree

- **WHEN** a Trace failure has focus at column 111, row 41 with width and height 41
- **THEN** JSON names those four values in `focus`
- **AND** the first-frame HTML still outlines the same rectangle and calls it a display focus
- **AND** its area region remains `whole_frame`

#### Scenario: A report without a display focus

- **WHEN** a WCAG or broadcast-rule failure is reported
- **THEN** `focus` is null and the existing still outline is retained

### Requirement: Schema changes are versioned

From the first release on, a change that removes or renames a field, changes its type or meaning,
or narrows the values it may hold SHALL raise the major number of `schema_version` and reset the
minor number, and a change that only adds a field or an enumeration value SHALL raise the minor
number. Before it, `schema_version` stays 1.0, as ADR 0329 records. Readers SHALL be able to
ignore fields and enumeration values they don't know.

#### Scenario: A field is added

- **WHEN** a release adds an optional field to the report
- **THEN** `schema_version` goes from `1.0` to `1.1`

#### Scenario: A field is renamed

- **WHEN** a release renames a field of the report
- **THEN** `schema_version` goes from `1.1` to `2.0`

### Requirement: A selected presentation names its source correspondence

An explicit-presentation report SHALL name spatial-bob-repeat, its interpolation assumption,
source and analysis formats, source-picture and sample counts, and duration provenance.
Reported failure and still locations SHALL retain presentation index, source picture and
field. Default fields SHALL retain their meanings; from the first release on, optional additions SHALL raise the minor schema version. The model SHALL NOT imply universal interlace coverage.

#### Scenario: A failure begins in the second field

- **GIVEN** a failure beginning at presentation sample 7 in a TFF sequence
- **WHEN** the report and its still identify the source
- **THEN** both name source picture 3 and its bottom field
- **AND** the still has the exact sample time used by analysis
