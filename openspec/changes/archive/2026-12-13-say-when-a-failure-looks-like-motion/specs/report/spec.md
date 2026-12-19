## ADDED Requirements

### Requirement: A luminance flash failure says what share looks like motion over non-repeating content

The report SHALL give, for a failure for luminance flashes that has balanced transitions, the
share of its transitions whose change a shift of the frame before explains, over content that
does not repeat within five steps along the shift, under the reading
`motion-over-non-repeating-content`. The share SHALL change no verdict, failure, area or count.

#### Scenario: A harmless pan fails

- **WHEN** a clip whose picture only moves fails a rule set for luminance flashes
- **THEN** its failure gives a motion share, and the note names the reading
- **AND** the verdict stays a fail

#### Scenario: The content repeats along the motion

- **WHEN** the picture repeats within five steps along the shift, as a laser grid does
- **THEN** those transitions are not counted as motion over non-repeating content

#### Scenario: The analysis passes

- **WHEN** no rule set fails
- **THEN** the motion step runs on no frame
