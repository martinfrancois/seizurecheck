## ADDED Requirements

### Requirement: Each still says which frame it shows

Each still's caption SHALL say which frame of the failure it shows: "First frame" at the failure's
start time, "Last frame" at its end time, and "Frame" for a failure whose start and end are one
time or for a still at any other time.

#### Scenario: The first and the last frame of a failure

- **WHEN** the caller passes a still at 67/30 s and one at 105/30 s for a WCAG failure from
  67/30 s to 105/30 s
- **THEN** the failure shows "First frame at 0:02.23, flash area outlined" and after it "Last
  frame at 0:03.50, flash area outlined"

#### Scenario: A failure of one frame

- **WHEN** the caller passes a still at the start of a failure that starts and ends at 67/30 s
- **THEN** the caption reads "Frame at 0:02.23, flash area outlined"

### Requirement: The stills of a failure found in the fields name their samples

For a failure found in the fields, the still of its first frame SHALL name the failure's `still`
sample and the still of its last frame its `last` sample. The report SHALL refuse a still at any
other time.

#### Scenario: The last still of a failure found in the fields

- **GIVEN** a failure found in the fields from presentation sample 67 to presentation sample 105
- **WHEN** the caller passes a still at each of the two sample times
- **THEN** the last still's caption names source picture 52, its bottom field and presentation
  sample 105
- **AND** a still at the time of sample 104 is refused

### Requirement: The marked picture

For a failure with a marked picture, the HTML report SHALL show it after the still of the first
frame. In it the pixels over the limit SHALL be white and every other pixel grey, and white SHALL
have a contrast of at least 7:1 to every grey in it. The picture SHALL NOT move.

#### Scenario: The place of the marked picture

- **WHEN** the caller passes a marked picture for a failure with two stills
- **THEN** the failure shows the first still, the marked picture and the last still in this order

#### Scenario: A bright frame

- **WHEN** a frame is white where no pixel is over the limit
- **THEN** the marked picture shows those pixels as the grey `#595959`

### Requirement: The caption of the marked picture

The caption of a marked picture SHALL say what white means, and give the time of the frame, the
number of pixels over the limit, their share of the frame and the fewest transitions each has. It
SHALL be the picture's text alternative too.

#### Scenario: A luminance failure

- **WHEN** the caller passes a marked picture for a luminance failure
- **THEN** its caption names the pixels over the limit in white and counts luminance transitions

### Requirement: The reason for no marked picture

For a failure without a marked picture, the HTML report SHALL show the reason the caller passes as a
sentence. It SHALL refuse a mark for a failure that does not exist.

#### Scenario: A pattern

- **WHEN** the caller passes the reason that the failure is a pattern
- **THEN** the failure says that no pixels are marked and that seizurecheck keeps the rectangle
  around a pattern, not its pixels

#### Scenario: A mark for a failure that doesn't exist

- **WHEN** the caller passes a mark for the third failure of a rule set with two
- **THEN** no report is written and the error names the rule set and the failure
