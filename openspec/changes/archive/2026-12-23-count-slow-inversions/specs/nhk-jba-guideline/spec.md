# Spec Delta

## ADDED Requirements

### Requirement: An inversion counts however long it takes

Rule 2 of the guideline, revised on 1 April 2020, limits inversions with strong contrast and abrupt
scene changes, and asks for an abrupt change of the scene changes alone. An inversion of the picture
SHALL therefore count with the scene changes however long it takes. This is an interpretation,
recorded in ADR 0530, and a result lists it as `an-inversion-counts-however-long-it-takes`.

#### Scenario: Four inversions a second in two steps

- **WHEN** the two halves of the frame swap black and 42.45 cd/m2 every 6 frames at 24 frames per
  second, over 20.92 cd/m2, in two steps 125 ms apart
- **THEN** the rule set fails for scene changes from the second step of the fourth swap
- **AND** every 8 frames it passes

#### Scenario: Four inversions a second in three steps

- **WHEN** the two halves swap black and 111.67 cd/m2 every 6 frames at 24 frames per second in three
  steps 83 ms apart
- **THEN** the rule set fails for scene changes

### Requirement: A slow change of the picture has the strength and the area of a scene change

A frame SHALL hold a slow change of the picture when at least 80% of its pixels have a transition
between turning points that is stronger than the strength limit. The change SHALL go on while at
least 80% of the frame goes the same way as before, pixel by pixel. A slow inversion and a scene
change SHALL count once when the change between them does not pause for 66 ms, and twice when it does.

#### Scenario: The strength of a slow inversion

- **WHEN** two halves of the frame swap black and 40.31 cd/m2 four times within a second, in two
  steps 100 ms apart
- **THEN** the rule set fails for scene changes
- **AND** with 39.61 cd/m2 it passes

#### Scenario: The area of a slow inversion

- **WHEN** 40% and 40% of the frame swap in this way
- **THEN** the rule set fails for scene changes
- **AND** with 40% and 39% it passes

#### Scenario: Dissolves that pass the strength slowly and then within 66 ms

- **WHEN** the two halves of the frame swap black and white three times within a second at 24 frames
  per second, each time in a linear dissolve of six frames
- **THEN** the rule set passes
- **AND** with four swaps it fails for scene changes
- **AND** with one swap every eight frames it passes

#### Scenario: A scene change long after a slow inversion

- **WHEN** the two halves of the frame swap within one frame, then half of the way back in two steps
  100 ms apart, the rest of the way within one frame 267 ms later, and again within one frame, at 30
  frames per second and with more than 40 cd/m2 each time
- **THEN** the rule set fails for scene changes from the last of the four

### Requirement: A slow change counts when it undoes the change before it

A slow change SHALL be an inversion when at least 80% of the frame goes the other way than in the
change of the picture before it and neither direction is 80% of the frame. The change it undoes SHALL
count too, at its own frame, unless one direction is 80% of it. No other slow change SHALL count.

#### Scenario: A slow change in one direction

- **WHEN** 80% of the frame goes one way and 20% the other in each of four slow changes, each of which
  undoes the one before
- **THEN** the rule set passes
- **AND** with 79% and 21% it fails for scene changes

#### Scenario: Slow changes to new pictures

- **WHEN** the picture changes four times within a second in two steps 100 ms apart, and in each
  change half of the pixels go on the way they went before
- **THEN** the rule set passes
- **AND** with each change in one step it fails for scene changes

### Requirement: A failure of slow inversions names its interpretation

A failure that only slow inversions bring above the limit SHALL rest on
`an-inversion-counts-however-long-it-takes`.

#### Scenario: What a failure of slow inversions rests on

- **WHEN** only slow inversions bring the count above three
- **THEN** the failure rests on `an-inversion-counts-however-long-it-takes`
- **AND** a failure of four scene changes within 66 ms does not
