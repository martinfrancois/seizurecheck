# Spec Delta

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

### Requirement: Each rule set gets its own verdict and the report gives none across them

The report SHALL give one entry per analysed rule set, in the order the command passes them, which
is the order of `RULE_SETS`: WCAG 2.3.1,
Trace 2024 proposal, ISO 9241-391, ITU-R BT.1702-3, Ofcom, NHK/JBA. Each SHALL have its identifier, its
short name, its name, its edition, whether it is a standard or a proposal, and its verdict `pass`
or `fail`. Each rule set SHALL appear at most once. The report SHALL NOT hold a verdict across rule
sets.

#### Scenario: Two rule sets disagree

- **WHEN** a video fails WCAG 2.2 Success Criterion 2.3.1 and passes ITU-R BT.1702-3
- **THEN** the report has one entry with verdict `fail` and one with verdict `pass`
- **AND** the report has no field that combines the two

#### Scenario: Every rule set

- **WHEN** a video is checked under every rule set
- **THEN** the entries' identifiers are `wcag-2-3-1`, `trace`, `iso-9241-391`,
  `itu-r-bt1702`, `ofcom` and `nhk-jba`, in this order, with the short names "WCAG
  2.3.1", "Trace 2024 proposal", "ISO 9241-391", "ITU-R BT.1702-3", "Ofcom" and "NHK/JBA"
- **AND** the Ofcom entry's edition is "issue of 18 July 2017", and the HTML report shows it next
  to the name

#### Scenario: A rule set is given twice

- **WHEN** the same rule set is given twice
- **THEN** no report is written and the error names the rule set
