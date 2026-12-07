## ADDED Requirements

### Requirement: A scene change has a direction only when 80% of the frame goes that way

A scene change SHALL have a direction, rising or falling, when the pixels that go in that
direction are at least 80% of the frame by themselves. Every other scene change SHALL be an
inversion: parts of the picture brighten while others darken, and neither part is 80% of the
frame. This is an interpretation, recorded in ADR 0338.

#### Scenario: Both directions at once

- **WHEN** 50% of the frame goes from black to white while 30% goes from white to black
- **THEN** the frame is a scene change, and it is an inversion
- **AND** with 50% and 29% it is no scene change

#### Scenario: Steps with 80 percent of the frame in one direction

- **WHEN** 80% of a ten by ten frame goes from black to white in four steps of more than
  40 cd/m2, two frames apart, while the other 20% goes from white to black in four such steps
- **THEN** each step is a rising scene change, the four are one run, and the rule set passes
- **AND** with 79% and 21% each step is an inversion and the rule set fails for scene changes

### Requirement: An inversion counts every time

An inversion SHALL begin a run of its own: it continues no scene change before it, and no scene
change after it continues it. This is an interpretation, recorded in ADR 0338.

#### Scenario: Equal parts

- **WHEN** 40% of the frame goes up while 40% goes down, and back, four times within one second
- **THEN** the rule set fails for scene changes
- **AND** with three such changes it passes

#### Scenario: One pixel in a hundred to either side of equal halves

- **WHEN** two parts of a ten by ten frame with 50 and 50, 51 and 49, or 49 and 51 pixels swap
  black and white four times within one second
- **THEN** the rule set fails for scene changes in each of the three
- **AND** with three swaps it passes in each

#### Scenario: Part of the frame stays as it is

- **WHEN** 64% of an 8-bit sRGB frame rises in four steps of more than 40 cd/m2 within one
  second, 16% falls in steps of more than 40 cd/m2 at the same frames and 20% stays black
- **THEN** the rule set fails for scene changes, because the 64% are four in five of the pixels
  that take part and less than 80% of the frame
- **AND** with 80% of the frame rising and 20% black throughout it passes

#### Scenario: A picture that inverts four, six and three times a second

- **WHEN** a checkerboard of two by two squares over the whole frame, a frame split into two
  thirds and one third, or a frame of one level swaps black and white every 6 frames at 24
  frames per second
- **THEN** the rule set fails for scene changes for each of the three pictures
- **AND** every 4 frames it fails for each, and every 8 frames it passes for each

#### Scenario: A scene change in one direction after an inversion

- **WHEN** one half of the frame rises while the other falls, then both halves rise twice, fall
  to black and rise to white, two frames apart
- **THEN** the inversion, the run of two rises, the fall and the last rise are four runs and the
  rule set fails for scene changes
- **AND** with a rise of both halves in place of the inversion, the three rises are one run and
  the rule set passes

#### Scenario: An inversion after a scene change in one direction

- **WHEN** both halves of the frame rise, then one rises while the other falls, then both rise
  and both fall to black, two frames apart
- **THEN** the rise, the inversion, the second rise and the fall are four runs and the rule set
  fails for scene changes
- **AND** with a rise of both halves in place of the inversion, the rule set passes

## REMOVED Requirements

### Requirement: A scene change has the direction of its larger part

**Reason**: The direction of the larger part, with rising for equal parts, made a picture with
equal parts that inverts pass rule 2 at any rate (issue 442, ADR 0338).

**Migration**: None. The requirement "A scene change has a direction only when 80% of the frame
goes that way" replaces it.
