# Spec Delta

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `2.4`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

### Requirement: The limit and the warnings in words

The HTML report SHALL say, for a failure whose limit is not the flash limit, the limit on scene
changes or the area limit of a pattern, which limit it broke, in words such as "Limit: the
strength of the relaxed tier, a run of more than 40 cd/m2". It SHALL say of a failure whose
clause is a recommendation that the clause is one. It SHALL show each warning with its kind,
time span, area and clause, and draw the limit above which a relaxed tier applies as its own line
in the chart.

#### Scenario: A failure of the tier's duration

- **WHEN** a failure breaks the duration of the relaxed tier from a transition at 0:00.50 to one
  at 0:02.75
- **THEN** the report says "Limit: the duration of the relaxed tier, flashing from 0:00.50 to
  0:02.75" and "lasted 2.25 s (the limit is 2 s; more than 2 s fails)"

#### Scenario: A recommendation

- **WHEN** a stationary pattern fails ISO 9241-391 5.3.1
- **THEN** the report says that the clause is a recommendation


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
  are balanced, followed by the words of the interpretation, which end "The still frames of this
  report show which it is."

#### Scenario: Few transitions are balanced

- **WHEN** a failure has 7,800 balanced transitions of 390,000 and names no interpretation
- **THEN** the HTML report says nothing about balanced transitions under it

#### Scenario: A share just under the whole

- **WHEN** 9,999 of 10,000 transitions are balanced
- **THEN** the share reads 99.9%, not 100%

### Requirement: Interpretations relied on and their lenient readings

Each rule set's entry SHALL list every interpretation its verdict relied on, with its
identifier, a title, the reading seizurecheck applies, its record and whether its lenient reading is
evaluated, applied, not evaluated or not there to test. That reading SHALL be the one in ADR
0165's table, or for an interpretation of the decoder the one its code gives. The report SHALL refuse a failure or warning that names one its
entry lacks. Refer to ADR 0014, ADR 0165 and ADR 0166.

#### Scenario: The reading seizurecheck applies

- **WHEN** a rule set relied on `saturated-red`
- **THEN** its interpretation in the JSON report has `applied_reading` "a red share of at least
  0.8"

#### Scenario: A failure names an interpretation the rule set does not list

- **WHEN** a failure or a warning names an interpretation that its rule set's entry does not list
- **THEN** no report is written and the error names the rule set and the interpretation

#### Scenario: A failure rests on a reading that is not evaluated

- **WHEN** a failure rests on an interpretation that its entry does not class as evaluated
- **THEN** no report is written and the error names the rule set and the interpretation

### Requirement: A failure says what the lenient readings do to it

Each failure SHALL give the interpretations it rests on, whether the lenient readings remove it
together, and the readings evaluated and not evaluated for it. Each rule set SHALL give its verdict
under the lenient readings. The sentences of the HTML report SHALL name each interpretation by the
reading seizurecheck applies, with its identifier in parentheses. Refer to ADR 0165 and ADR 0166.

#### Scenario: A failure rests on an interpretation alone

- **WHEN** the report is given a red flash failure of ITU-R BT.1702-3 that rests on the saturated
  red interpretation
- **THEN** the report writes that the failure rests on it alone, and the HTML report says that
  under its lenient reading seizurecheck would not report it: "a red share of at least 0.8
  (saturated-red)"

#### Scenario: A failure marked as resting on no interpretation it names

- **WHEN** a failure's `rests_on_interpretation` disagrees with its `rests_on`
- **THEN** no report is written and the error names the rule set

#### Scenario: A verdict under the lenient readings against the failures

- **WHEN** a rule set's verdict under the lenient readings is a pass and one of its failures
  remains under them, or it is a fail and every failure is removed
- **THEN** no report is written and the error names the rule set

#### Scenario: A failure that remains

- **WHEN** a failure remains under every evaluated reading
- **THEN** the HTML report names the readings seizurecheck does not evaluate for it, each by the
  reading seizurecheck applies with its identifier, and says the failure can still rest on one of them

#### Scenario: A rule set under the lenient readings

- **WHEN** a rule set fails and every failure is removed under the lenient readings
- **THEN** the HTML report says the video would pass under the lenient readings seizurecheck
  evaluates for this rule set, and that the verdict is the one of the readings seizurecheck applies

## ADDED Requirements

### Requirement: A failure for scene changes gives its limit with its count

The HTML report SHALL give a failure for scene changes its limit with its count, and its area
against the share of the frame that makes a frame a scene change, with no "Limit:" line.

#### Scenario: A failure for scene changes

- **WHEN** the whole frame changes in at least 4 scene changes within one second
- **THEN** the report says "at least 4 scene changes in one second (the limit is 3; more than 3
  fails)" and "100% of the frame (80% or more makes a frame a scene change)"
- **AND** it does not say "Limit: scene changes"

### Requirement: A relaxed-tier warning speaks of its own time span

A relaxed-tier warning SHALL say that the flashing of its time span stays within the limits only
under the relaxed tier. It SHALL NOT speak of the video, because other flashing can fail it.

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** one span of a video stays within the limits only under the relaxed tier of the NHK/JBA
  guideline and another span fails it
- **THEN** the verdict is a fail and the warning says that the flashing in its time span stays
  within the limits only under the tier of this rule set that allows more flashes for a short time
- **AND** the warning does not say that the video passes

### Requirement: The HTML report points at its own still frames

Where the words of an interpretation name the HTML report, the HTML report SHALL name itself as
"this report", under a failure and in its list of interpretations. The summary and the JSON report
SHALL keep the words as the analysis gives them.

#### Scenario: The motion note in the HTML report

- **WHEN** a failure names `motion-counts-as-flashing`
- **THEN** the HTML report ends its words with "The still frames of this report show which it is."
- **AND** the JSON report ends them with "The still frames of the HTML report show which it is."
