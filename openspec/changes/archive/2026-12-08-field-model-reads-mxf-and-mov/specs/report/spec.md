## ADDED Requirements

### Requirement: The report says why the fields were not measured

For an interlaced file whose fields were not measured, the summary SHALL say "The fields were
not measured" and why, the JSON report SHALL give the same reason as `fields_not_measured`, and
the HTML report SHALL show it. A report whose fields were measured, and the report of a
progressive file, SHALL NOT hold `fields_not_measured`.

#### Scenario: A file the field model refuses at its first picture

- **GIVEN** an interlaced MOV file whose sample table gives its pictures two durations
- **WHEN** the command writes its reports
- **THEN** `fields_not_measured` says that the field model cannot prove the exact time of each picture
  and names the two durations
- **AND** the summary and the HTML report say the same

#### Scenario: A progressive file

- **GIVEN** a progressive file
- **WHEN** the command writes its report
- **THEN** the report holds no `fields_not_measured`
