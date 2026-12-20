## MODIFIED Requirements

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

#### Scenario: Failures in fields measured on both displays

- **WHEN** a rule set finds a failure on each display in the fields
- **THEN** the combined result names the fields and the correct display on each failure
- **AND** a failure missing its display prevents the results from combining
