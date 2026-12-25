## MODIFIED Requirements

### Requirement: Still frames with the flash area outlined

The HTML report SHALL embed the still frames the caller passes for a failure next to that failure.
The outline on each SHALL be the display focus where there is one, else the window the area was
measured in, else the flash area, or the pattern area for a pattern failure. The report SHALL refuse
a still frame for a failure that does not exist, one whose pixel data does not match its size, and
one whose outline reaches outside it.

#### Scenario: A still for a failure

- **WHEN** the caller passes one still frame with an outline for the first ITU-R failure
- **THEN** that failure shows the frame as a PNG with a rectangle over the outlined area

#### Scenario: A still for a failure that doesn't exist

- **WHEN** the caller passes a still frame for the third failure of a rule set with two
- **THEN** no report is written and the error names the rule set and the failure

#### Scenario: An outline outside the still

- **WHEN** the caller passes a still frame 64 pixels wide with an outline from column 40 that is
  32 pixels wide
- **THEN** no report is written and the error names the rule set and the failure

### Requirement: Viewing-condition warning

When the viewing condition is the default, the HTML report SHALL say on its first screen which
display and viewing distances the verdicts assume and that stating the real screen and distance
gives verdicts for that viewing condition. When the user stated the viewing condition, the report SHALL show
it without the warning. Refer to ADRs 0021, 0339 and 0431.

#### Scenario: Default viewing condition

- **WHEN** the user stated no viewing condition
- **THEN** the report warns that the verdicts assume a 1920 x 1080 CSS-pixel display and patterns
  seen from 3 to 9 picture heights

#### Scenario: Stated viewing condition

- **WHEN** the user stated a screen of 1,210 x 680 mm seen from 2,500 mm
- **THEN** the report shows those values and no viewing-condition warning

### Requirement: Each failure names the display it was measured on

In an entry that lists another display in `also_measured_with`, every failure and every warning
SHALL name the display it was measured on: the JSON report as `measured_with`, the HTML report in
a sentence under the failure or at the end of the warning. An entry measured on one display SHALL
name none: in its JSON `also_measured_with` SHALL be empty and each `measured_with` null. Refer to
ADR 0433.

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
