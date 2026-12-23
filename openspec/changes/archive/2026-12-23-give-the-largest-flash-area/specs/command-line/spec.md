## ADDED Requirements

### Requirement: The summary says how close a pass came to the area limit

Where a rule set passes and gives a largest flash area, the summary SHALL give it in a row of the
rule set, with its time, its share of the frame and the area limit. The row SHALL give its frame
with the timecode, or its place in a later pass of a looping image, where the row of a failure gives
them. Where a rule set fails, the summary SHALL leave it to the reports.

#### Scenario: A box just under a quarter of the frame

- **WHEN** a white box over 23.61% of the frame flashes on black at 12 frames per second and
  `--rule-set itu-r-bt1702` checks it
- **THEN** the row of ITU-R BT.1702-3 says "pass" and gives "0:00.58  largest luminance flash area:
  23.6% of the frame (limit 25%)"

#### Scenario: A still video

- **WHEN** a video that never changes is checked
- **THEN** the summary has no row about a flash area
