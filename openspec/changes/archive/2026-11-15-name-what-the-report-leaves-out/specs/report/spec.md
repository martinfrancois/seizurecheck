# Spec Delta

## REMOVED Requirements

### Requirement: What seizurecheck does not check yet

**Reason**: Its scenario "Everything checked" no longer holds: every report names flashes on a
moving object. The requirement is now "The report names what seizurecheck does not check".

**Migration**: The JSON field `not_checked` keeps its type. A reader that expected an empty list
now finds one or two entries.

## ADDED Requirements

### Requirement: The report names what seizurecheck does not check

The report SHALL list what seizurecheck does not check yet in the video, and the HTML report SHALL say
so next to the verdicts. Every report SHALL name flashes on a moving object. A report of a video
with a frame that holds two interlaced fields, or whose stream says it does, SHALL also name flashes
between the two fields of an interlaced frame. Refer to ADR 0159
(`docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`).

#### Scenario: Patterns not checked

- **WHEN** a report is given regular patterns as not checked
- **THEN** it lists them as not covered by any verdict, and the HTML report says that a pass says
  nothing about them

#### Scenario: A progressive video

- **WHEN** the command writes a report of a video whose frames are all progressive
- **THEN** its list of what seizurecheck does not check yet is `flashes on a moving object`

#### Scenario: An interlaced video

- **WHEN** the command writes a report of a video whose first frame holds two fields
- **THEN** its list is `flashes on a moving object` and `flashes between the two fields of an
  interlaced frame`

#### Scenario: A progressive video with interlaced frames later

- **WHEN** the first frame of a video is progressive and the decoder counts later frames of
  another field order
- **THEN** its list also names flashes between the two fields of an interlaced frame

#### Scenario: A stream that says it is interlaced

- **WHEN** every frame of a video is flagged progressive and the stream's parameters say it is
  interlaced
- **THEN** its list also names flashes between the two fields of an interlaced frame

## MODIFIED Requirements

### Requirement: Interpretations relied on

Each rule set's entry SHALL list every interpretation its verdict relied on, with its
identifier, a title and its record, and the report SHALL refuse a failure or warning that names
one its entry lacks. The command SHALL mark no failure as resting on an interpretation alone
until the analysis says which do (ADR 0110). Issue 34 will change this. Refer to ADR 0014.

#### Scenario: A failure rests on an interpretation alone

- **WHEN** the report is given a red flash failure of ITU-R BT.1702-3 that names the saturated red
  interpretation and is marked as resting on an interpretation alone
- **THEN** the report writes both

#### Scenario: A failure names an interpretation the rule set does not list

- **WHEN** a failure or a warning names an interpretation that its rule set's entry does not list
- **THEN** no report is written and the error names the rule set and the interpretation

#### Scenario: A failure rests on an interpretation it does not name

- **WHEN** a failure is marked as resting on an interpretation alone and names none
- **THEN** no report is written and the error names the rule set

#### Scenario: The command marks no failure as resting on an interpretation

- **WHEN** the command writes a report with a failure
- **THEN** the failure is not marked as resting on an interpretation alone
