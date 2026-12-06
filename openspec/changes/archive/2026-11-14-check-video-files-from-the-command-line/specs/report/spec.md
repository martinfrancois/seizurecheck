# Spec Delta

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

### Requirement: Each rule set shows its evidence

For each rule set the HTML report SHALL show its name, analysis version and verdict; whether the
verdict is provisional or the rule set is a proposal; each failure with its clause, time span,
measurements against limits and area; a timeline of failures and warnings over the video; a
static chart of the transition count over time with the count limit; the window it measured in;
the interpretations relied on, each linked to its decision record; its evidence notes; and the
warnings.

#### Scenario: A failure inside a WCAG window

- **WHEN** a WCAG failure covers 22,400 pixels of a 341 x 256 window at column 800 and row 400
- **THEN** the report shows 25.7% of that window, its size and position, and the clause

#### Scenario: A failure that rests on an interpretation alone

- **WHEN** a failure rests on an interpretation alone
- **THEN** the report says it would pass under the lenient reading and names the
  interpretation

#### Scenario: A provisional verdict

- **WHEN** a rule set's verdict is provisional
- **THEN** the report says so next to the verdict

## ADDED Requirements

### Requirement: A count can be a lower bound

A measured value SHALL say when it is a lower bound, because the analysis stopped counting there.

#### Scenario: A count that stopped at the limit

- **WHEN** the analysis counted transitions up to one more than the limit of 6 and stopped
- **THEN** the measurement gives 7 and says that it is a lower bound

### Requirement: A window past the edge of the frame

A window that reaches past the edge of the frame SHALL give its position inside the frame and keep
the pixels of the whole window as the region the share is taken of.

#### Scenario: A window larger than the frame

- **WHEN** a window of 2,000 by 2,000 pixels is measured on a 1920 by 1080 frame
- **THEN** the failure gives the part of the window inside the frame as its position and size
- **AND** the share is taken of the 4,000,000 pixels of the whole window

### Requirement: What the counts cover

Each rule set's entry SHALL say whether its stretches of the transition count cover the whole video
or only the failures. When only the failures, the stretches give the count during each failure,
and a time outside them may have had a count at or below the limit.

#### Scenario: Counts known only for the failures

- **WHEN** the analysis knows the count only where it broke the limit
- **THEN** the entry says that its stretches cover the failures only
- **AND** the HTML report says under the chart that counts at or below the limit are not shown

#### Scenario: Counts of the whole video

- **WHEN** the analysis knows the count for the whole video
- **THEN** the entry says that its stretches cover the whole video

### Requirement: A measurement in words

The HTML report SHALL show a measurement as the measured value, the limit and the condition that
fails, in words such as "7 transitions in one second (the limit is 6; more than 6 fails)".

#### Scenario: A measurement against its limit

- **WHEN** a failure counted at least 7 transitions in one second against a limit of more than 6
- **THEN** the report shows "at least 7 transitions in one second (the limit is 6; more than 6
  fails)"

### Requirement: The photometric model of a verdict

Each rule set's entry SHALL name the photometric model its verdict measured the video with: the
curve from code values to light and the white or peak of that curve in cd/m2. The HTML report
SHALL show it with the verdict.

#### Scenario: SDR video under ITU-R BT.1702-3

- **WHEN** an SDR video is analysed under ITU-R BT.1702-3
- **THEN** the entry names the BT.1886 curve with white at 200 cd/m2

#### Scenario: PQ content

- **WHEN** PQ content is analysed under any rule set
- **THEN** the entry names the PQ curve with its peak at 10,000 cd/m2

### Requirement: Evidence notes

Each rule set's entry SHALL list the evidence notes of its limits, each with an identifier, the
sentence a reader sees and the decision record with the sources. The HTML report SHALL print them
with the rule set. Refer to ADR 0069
(`docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md`).

#### Scenario: The red distance

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry lists the evidence note `red-distance-has-thin-evidence` with ADR 0016

### Requirement: The window of a rule set

Each rule set's entry SHALL give the size in pixels of the frame of the window its area limit was
measured in, and no window for a rule set that measures the whole frame.

#### Scenario: WCAG under the default viewing condition

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 without a stated screen
- **THEN** the entry gives a window of 341 by 256 pixels

#### Scenario: A rule set on the whole frame

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry gives no window

### Requirement: What seizurecheck does not check yet

The report SHALL list what seizurecheck does not check yet, such as regular patterns while seizurecheck
does not check them, and the HTML report SHALL say so next to the verdicts.

#### Scenario: Patterns not checked

- **WHEN** the analysis checks no regular patterns
- **THEN** the report lists regular patterns as not covered by any verdict
