## MODIFIED Requirements

### Requirement: A pixel with more transitions than the analysis keeps dates the flashing early

Where a pixel had more transitions in the first second of the flashing than the analysis keeps
for it, the duration SHALL run from the first frame of that second, and the result SHALL list
the interpretation `relaxed-duration-from-the-start-of-the-second`. This is an interpretation,
recorded in ADR 0086.

#### Scenario: More transitions than the analysis keeps

- **WHEN** at 60 frames per second a quarter of the frame changes at every frame from frame 1 on,
  and from frame 106 on one more pixel has more than three flashes within one second
- **THEN** the duration runs from frame 47, the first frame of the second before frame 106, and
  the result lists `relaxed-duration-from-the-start-of-the-second`
- **AND** the rule set passes with a warning when the fast changes end at frame 167, and fails
  when they end at frame 168

#### Scenario: Gentle flashing shorter than two seconds in a batch

- **WHEN** at 25 frames per second half of the frame has a gentle transition at every third frame
  over 48 frames, and the frames are analysed in batches
- **THEN** the rule set passes with a warning at every width, as when analysed frame by frame
- **AND** the result does not list `relaxed-duration-from-the-start-of-the-second`
