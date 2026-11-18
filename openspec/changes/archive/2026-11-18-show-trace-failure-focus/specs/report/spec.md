## ADDED Requirements

### Requirement: A failure can name a display focus separately from its measured area

JSON schema 2.8 SHALL add optional `focus` to a failure, as a rectangle with `x`, `y`, `width`
and `height` in source-frame pixels. A reported Trace failure SHALL name its first-frame
display focus; other failures SHALL serialize null. This field SHALL NOT replace or alter
`area.region`, the measured area or its limit.

#### Scenario: Trace JSON and HTML agree

- **WHEN** a Trace failure has focus at column 111, row 41 with width and height 41
- **THEN** JSON names those four values in `focus`
- **AND** the first-frame HTML still outlines the same rectangle and calls it a display focus
- **AND** its area region remains `whole_frame`

#### Scenario: A report without a display focus

- **WHEN** a WCAG or broadcast-rule failure is reported
- **THEN** `focus` is null and the existing still outline is retained

## MODIFIED Requirements

### Requirement: Still frames with the flash area outlined

The HTML report SHALL embed the still frames the caller passes for a failure, each with the
display focus outlined when present, otherwise its flash area, next to that failure. It SHALL refuse a still frame for a failure that
does not exist, one whose pixel data does not match its size, and one whose outline reaches
outside it.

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
