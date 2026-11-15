# Spec Delta

## MODIFIED Requirements

### Requirement: More than three scene changes within one second break the limit

Under rule 2, scene changes SHALL be counted like the transitions of a pixel: consecutive scene
changes in one direction are one run while each comes less than one second after the one before,
a run counts once at its first scene change, and the rule set SHALL fail at a frame when more than
three runs began within one second. The failure SHALL name rule 2 and the limit on scene changes.
This is an interpretation, recorded in ADR 0050 and ADR 0157.

#### Scenario: Three scene changes within one second

- **WHEN** the whole frame changes between black and white three times within one second
- **THEN** the rule set passes

#### Scenario: Four scene changes within one second

- **WHEN** it changes four times in turn within one second
- **THEN** the rule set fails for scene changes, with 4 in the failure
- **AND** with the fourth exactly one second after the first, it passes

#### Scenario: Four steps in one direction

- **WHEN** the whole frame goes from black to white in four steps of more than 40 cd/m2 each and
  back to black in one
- **THEN** the rule set passes, because the four steps up are one run

#### Scenario: A step up one second after the last step up

- **WHEN** the whole frame steps up by more than 40 cd/m2, steps up again exactly one second
  later and then changes three more times in turn, two frames apart, at 30 frames per second
- **THEN** the second step up starts a run, the first of four within one second, and the rule set
  fails for scene changes
- **AND** with the second step up 29 frames after the first, it continues the first run, three
  runs follow, and the rule set passes

#### Scenario: Flashing that breaks both rules

- **WHEN** the whole frame changes between black and white seven times in turn within one second
- **THEN** the rule set fails for scene changes from the fourth change and for the strength of
  the relaxed tier from the seventh

#### Scenario: Other frame rates

- **WHEN** four scene changes span 23 frames at 24 frames per second, 59 frames at 60, or 29
  frames at 30,000/1,001
- **THEN** the rule set fails
- **AND** with one frame more at each rate it passes

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "NHK/JBA guideline" and its edition as "revision of 1
April 2020", and its verdicts are not provisional. Its analysis version SHALL be 3 and SHALL go
up with every change that could alter a verdict against this guideline, as ADR 0032 records.
Version 1 checked luminance flashes, red flashes and scene changes on SDR and HDR content, and
no regular pattern.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers flashes and scene changes only, and no regular pattern

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** a transition in the direction of the pixel's last one continued that run however long
  ago the last one was

#### Scenario: The third analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names the NHK/JBA guideline, revision of 1 April 2020, analysis version 3,
  not provisional
