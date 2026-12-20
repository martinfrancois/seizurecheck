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

### Requirement: The window of a rule set

Each rule set's entry SHALL give the size in pixels of the frame of the window its area limit was
measured in, and no window for a rule set that measures the whole frame. Where a stated screen
adds other windows, the entry SHALL also give their sizes in `other_windows`, and leave the field
out where there are none.

#### Scenario: WCAG under the default viewing condition

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 without a stated screen or a size
  shown at
- **THEN** the entry gives a window of 341 by 256 pixels

#### Scenario: A rule set on the whole frame

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry gives no window

#### Scenario: WCAG on a stated screen

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 for a screen of 509 by 286 mm seen
  from 711 mm
- **THEN** the entry gives a window of 468 by 351 pixels and other windows of 368 by 469
- **AND** the HTML report names both windows and says a frame fails when it fails in any of them
