# Spec Delta

## Purpose

What the report of one analysis contains, for a person and for a script, and how its JSON form
stays a stable, versioned contract that other programs can rely on.

## ADDED Requirements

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

### Requirement: Schema changes are versioned

A change that removes or renames a field, changes its type or meaning, or narrows the values it
may hold SHALL raise the major number of `schema_version` and reset the minor number. A change
that only adds a field or an enumeration value SHALL raise the minor number. Readers SHALL be
able to ignore fields and enumeration values they don't know.

#### Scenario: A field is added

- **WHEN** a release adds an optional field to the report
- **THEN** `schema_version` goes from `1.0` to `1.1`

#### Scenario: A field is renamed

- **WHEN** a release renames a field of the report
- **THEN** `schema_version` goes from `1.1` to `2.0`

### Requirement: One verdict per rule set and no overall verdict

The report SHALL give one entry per analysed rule set, in the order the rule sets were analysed,
each with its identifier, its name, whether it is a standard or a proposal, its verdict `pass` or
`fail`, and whether the verdict is a provisional verdict. Each rule set SHALL appear at most
once. The report SHALL NOT hold a verdict across rule sets.

#### Scenario: Two rule sets disagree

- **WHEN** a video fails WCAG 2.2 Success Criterion 2.3.1 and passes ITU-R BT.1702-3
- **THEN** the report has one entry with verdict `fail` and one with verdict `pass`
- **AND** the report has no field that combines the two

#### Scenario: A provisional verdict is reported

- **WHEN** a rule set's verdict is a provisional verdict, as every ISO 9241-391 verdict is
- **THEN** its entry marks the verdict as provisional

#### Scenario: A rule set is given twice

- **WHEN** the same rule set is given twice
- **THEN** no report is written and the error names the rule set

### Requirement: A fail lists its failures and a pass lists none

A rule set's verdict SHALL be `fail` exactly when its entry lists at least one failure. The report
SHALL refuse to be written when a verdict contradicts the failures, and SHALL say which rule set
is wrong.

#### Scenario: A fail without a failure

- **WHEN** a rule set's verdict is `fail` and it lists no failure
- **THEN** no report is written and the error names the rule set

#### Scenario: A pass with a failure

- **WHEN** a rule set's verdict is `pass` and it lists a failure
- **THEN** no report is written and the error names the rule set

### Requirement: Each failure carries its evidence

Each failure SHALL give what failed (luminance flash, red flash or scene change), the clause it
broke, its start and end time, every measured value next to its limit and the comparison that
fails, and the flash area in pixels and as a share of the region it was measured in, with the
window position when the region is a window. A time SHALL be given in seconds and as an exact
fraction of seconds.

#### Scenario: A luminance flash fails ITU-R BT.1702-3

- **WHEN** a video has 8 luminance transitions within one second over 25.19% of the frame
  from 67/30 s (about 2.23 s) to 3.5 s
- **THEN** the failure names the clause, 8 transitions against a limit of more than 6, and the
  flash area in pixels and as the share 0.2519 of the frame, against a limit of more than 0.25

#### Scenario: A failure inside a WCAG window

- **WHEN** a failure is measured inside a 341 x 256 window at column 800 and row 400
- **THEN** the failure gives the window's position and size and the share of the window

### Requirement: End before start is refused

The report SHALL refuse to be written when a failure, a warning or a stretch of the transition
count ends before it starts.

#### Scenario: A failure ends before it starts

- **WHEN** a failure starts at 3 s and ends at 2 s
- **THEN** no report is written and the error names the rule set

### Requirement: Interpretations relied on

Each rule set's entry SHALL list every interpretation its verdict relied on, with the
interpretation's identifier, a title and the decision record that settles it. Each failure and
warning SHALL name the interpretations it relied on, and each failure SHALL say whether it rests
on an interpretation alone, so that it would not be a failure under the lenient reading. Refer to
ADR 0014 (`docs/adr/0014-fill-gaps-with-named-interpretations.md`).

#### Scenario: A failure rests on an interpretation alone

- **WHEN** a red flash fails ITU-R BT.1702-3 only because of the saturated red interpretation
- **THEN** the failure names that interpretation and is marked as resting on an interpretation
  alone

#### Scenario: A failure names an interpretation the rule set does not list

- **WHEN** a failure or a warning names an interpretation that its rule set's entry does not list
- **THEN** no report is written and the error names the rule set and the interpretation

#### Scenario: A failure rests on an interpretation it does not name

- **WHEN** a failure is marked as resting on an interpretation alone and names none
- **THEN** no report is written and the error names the rule set

### Requirement: Warnings are apart from the verdict

Each rule set's entry SHALL list its warnings, such as extended flashing and the use of the
NHK/JBA relaxed tier, each with its clause and time span, apart from its failures. A warning
SHALL NOT change the verdict. Refer to
ADR 0035 (`docs/adr/0035-extended-flashing-is-a-warning.md`).

#### Scenario: Extended flashing in a passing video

- **WHEN** a video passes ITU-R BT.1702-3 and flashes near the limit for 6 s
- **THEN** the entry has verdict `pass` and one warning of kind extended flashing with its time
  span

### Requirement: Transition count over time

Each rule set's entry SHALL give, per kind of flash, the stretches of time in which the count the
rule set compares with its limit was above zero, with that count. The count is the number of
transitions within the last second that the rule set's flash area reached.

#### Scenario: A stretch of flashing

- **WHEN** the count of luminance transitions is 4 from 1 s to 2 s and zero elsewhere
- **THEN** the entry lists one luminance stretch from 1 s to 2 s with the count 4

### Requirement: Viewing condition recorded

The report SHALL record the viewing condition and whether the user stated it or seizurecheck used its
default. A default condition SHALL carry the values it assumes: the display size in CSS pixels
and the viewing distance for patterns in picture heights. A stated condition SHALL carry the
screen's width and height and the viewing distance in millimetres.

#### Scenario: No viewing condition was stated

- **WHEN** the user stated no viewing condition
- **THEN** the report records the source `default`, a display of 1920 x 1080 CSS pixels and a
  pattern viewing distance of 3.2 picture heights

#### Scenario: The user stated a viewing condition

- **WHEN** the user stated a screen of 1,210 x 680 mm seen from 2,500 mm
- **THEN** the report records the source `stated` with those three values

### Requirement: Versions recorded

The report SHALL give the tool version, and each rule set's entry SHALL give its analysis
version. Refer to
ADR 0032 (`docs/adr/0032-tool-version-and-analysis-version-per-standard.md`).

#### Scenario: Versions in a report

- **WHEN** seizurecheck 0.1.0 writes a report with the ITU-R BT.1702-3 rule set at analysis version 3
- **THEN** the report gives the tool version `0.1.0` and that entry gives analysis version 3

### Requirement: Input file identified without its location

The report SHALL identify the input file by its file name without any directory, its size in
bytes and its SHA3-256 fingerprint as 64 lowercase hexadecimal digits. It SHALL also give the
video's frame size, duration and colour description. A file name that holds a directory
separator SHALL be refused.

#### Scenario: A file is identified

- **WHEN** the input file is `clip.mp4` of 1,048,576 bytes
- **THEN** the report gives the name `clip.mp4`, the size 1048576 and the fingerprint as 64
  lowercase hexadecimal digits

#### Scenario: A path is given as the file name

- **WHEN** the file name given to the report is `/home/user/clip.mp4` or `videos\clip.mp4`
- **THEN** no report is written and the error says the name holds a directory

### Requirement: Identical input gives identical bytes

Two reports built from equal input SHALL be byte for byte identical on every platform. The JSON
SHALL hold no time of the run, no absolute path and no value that depends on the machine, and
its keys SHALL come in a fixed order.

#### Scenario: The same analysis twice

- **WHEN** the same analysis result is written as JSON twice, on Linux and on Windows
- **THEN** the two documents are equal byte for byte

### Requirement: No video is called safe

The report and its schema SHALL NOT use the words "safe" or "unsafe" in any key, value or
description. Refer to
ADR 0007 (`docs/adr/0007-definite-verdict-per-standard-and-version.md`).

#### Scenario: A video passes every rule set

- **WHEN** a video passes every rule set
- **THEN** neither the JSON report nor the schema contains the word "safe" or "unsafe"
