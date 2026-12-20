## MODIFIED Requirements

### Requirement: Still frames with the flash area outlined

The HTML report SHALL embed the still frames the caller passes for a failure, each with the
display focus outlined when present, otherwise its flash area, next to that failure. Each
still's caption SHALL say which frame of the failure it shows: "First frame" at the failure's
start time, "Last frame" at its end time, and "Frame" for a failure whose start and end are one
time or for a still at any other time. It SHALL refuse a still frame for a failure that does not
exist, one whose pixel data does not match its size, and one whose outline reaches outside it.

#### Scenario: A still for a failure

- **WHEN** the caller passes one still frame with an outline for the first ITU-R failure
- **THEN** that failure shows the frame as a PNG with a rectangle over the outlined area

#### Scenario: The first and the last frame of a failure

- **WHEN** the caller passes a still at 67/30 s and one at 105/30 s for a WCAG failure from
  67/30 s to 105/30 s
- **THEN** the failure shows "First frame at 0:02.23, flash area outlined" and after it "Last
  frame at 0:03.50, flash area outlined"

#### Scenario: A failure of one frame

- **WHEN** the caller passes a still at the start of a failure that starts and ends at 67/30 s
- **THEN** the caption reads "Frame at 0:02.23, flash area outlined"

#### Scenario: A still for a failure that doesn't exist

- **WHEN** the caller passes a still frame for the third failure of a rule set with two
- **THEN** no report is written and the error names the rule set and the failure

#### Scenario: An outline outside the still

- **WHEN** the caller passes a still frame 64 pixels wide with an outline from column 40 that is
  32 pixels wide
- **THEN** no report is written and the error names the rule set and the failure

### Requirement: A selected presentation names its source correspondence

A report with a field measurement SHALL name spatial-bob-repeat, its interpolation assumption,
source and analysis formats, source-picture and sample counts, and duration provenance.
Reported failure and still locations of the fields SHALL retain presentation index, source
picture and field. The still of a failure's first frame SHALL name its `still` sample, and the
still of its last frame its `last` sample; a still at any other time SHALL be refused. Default
fields SHALL retain their meanings; from the first release on, optional additions SHALL raise the
minor schema version. The model SHALL NOT imply universal interlace coverage.

#### Scenario: A failure begins in the second field

- **GIVEN** a failure beginning at presentation sample 7 in a TFF sequence
- **WHEN** the report and its still identify the source
- **THEN** both name source picture 3 and its bottom field
- **AND** the still has the exact sample time used by analysis

#### Scenario: The last still of a failure found in the fields

- **GIVEN** a failure found in the fields from presentation sample 67 to presentation sample 105
- **WHEN** the caller passes a still at each of the two sample times
- **THEN** the last still's caption names source picture 52, its bottom field and presentation
  sample 105
- **AND** a still at the time of sample 104 is refused
