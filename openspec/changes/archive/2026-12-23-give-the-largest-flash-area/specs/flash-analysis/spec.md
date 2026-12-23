## ADDED Requirements

### Requirement: The largest flash area within the area limit

For a rule set whose area limit is a share of the whole frame, the result SHALL give, per kind of
flash, the largest flash area of a reported frame and the first frame that had it. The flash area is
the pixels with more transitions within the counting window than the flash limit allows. For any other
rule set the result SHALL say that it does not measure the area. Refer to ADR 0531
(`docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`).

#### Scenario: A flash just within the limit

- **WHEN** 24% of the frame flash with seven changes, the last one at frame 14, and the rest is black
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline pass and give a largest
  luminance flash area of 24% of the frame at frame 14

#### Scenario: A rule set that measures its area in a window

- **WHEN** WCAG 2.3.1 and the Trace Center 2024 proposal check a video, with a flash or without one
- **THEN** neither result has a list of largest flash areas

#### Scenario: A flash under grain

- **WHEN** 10% of the frame flash with seven changes and the rest changes at every frame by less than
  the critical difference
- **THEN** the largest luminance flash area is 10% of the frame

### Requirement: No largest flash area beside a failure or without a flash

The result SHALL give no largest flash area for a kind with a flash failure, for a kind whose largest
area is over the area limit, and for a kind without a pixel over the flash limit. A scene change
failure SHALL leave the largest luminance flash area in place. Red flashes that only a reading of
gradual changes finds SHALL NOT enter.

#### Scenario: Three flashes

- **WHEN** the whole frame changes six times within a second and never again
- **THEN** the result gives no largest flash area

#### Scenario: A failure of the same kind

- **WHEN** 24% of the frame flash with seven changes and 30% of the frame do so two seconds later
- **THEN** the rule set fails and gives no largest luminance flash area

#### Scenario: Too many scene changes beside a small flash

- **WHEN** 24% of the frame flash with seven changes, and later the scene changes too often for the
  NHK/JBA guideline
- **THEN** the guideline fails for its scene changes and gives a largest luminance flash area of 24%
  of the frame
