# Spec Delta

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `2.2`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

## ADDED Requirements

### Requirement: A failure for luminance flashes says how many of its transitions are balanced

A failure for luminance flashes with balanced transitions SHALL give, in `balanced_transitions`,
the transitions of the pixels of its flash area added up over its frames, how many of them are
balanced, and the second number divided by the first. Every other failure SHALL give null there.
The numbers SHALL NOT change any other part of a failure. See ADR 0158
(`docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`).

#### Scenario: A failure with balanced transitions

- **WHEN** a failure for luminance flashes has 2,400,000 transitions of which 1,464,000 are
  balanced
- **THEN** its `balanced_transitions` holds `transitions` 2400000, `balanced` 1464000 and
  `share` 0.61

#### Scenario: A red flash

- **WHEN** a failure is for red flashes
- **THEN** its `balanced_transitions` is null

### Requirement: No failure of another kind carries balanced transitions

A report SHALL NOT be written when a failure that is not for luminance flashes carries balanced
transitions.

#### Scenario: The numbers on another kind

- **WHEN** a failure for red flashes is given balanced transitions
- **THEN** no report is written and the error names the rule set

### Requirement: A failure that names an interpretation without resting on it says so in words

Under a failure that names interpretations and does not rest on them alone, the HTML report SHALL
give the words of each of those interpretations. Where the failure has balanced transitions, the
report SHALL first say what share of the failure's transitions is balanced, in percent with at
most one decimal, rounded down. Under a failure that names no interpretation the HTML report
SHALL say nothing about balanced transitions. The report SHALL NOT say that a failure is motion.

#### Scenario: Most transitions are balanced

- **WHEN** a failure has 1,464,000 balanced transitions of 2,400,000 and names the interpretation
  `motion-counts-as-flashing`
- **THEN** the HTML report says under the failure that 61% of the transitions of this failure
  are balanced, followed by the words of the interpretation

#### Scenario: Few transitions are balanced

- **WHEN** a failure has 7,800 balanced transitions of 390,000 and names no interpretation
- **THEN** the HTML report says nothing about balanced transitions under it

#### Scenario: A share just under the whole

- **WHEN** 9,999 of 10,000 transitions are balanced
- **THEN** the share reads 99.9%, not 100%
