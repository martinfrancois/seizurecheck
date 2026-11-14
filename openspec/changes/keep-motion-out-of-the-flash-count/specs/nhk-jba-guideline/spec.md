# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "NHK/JBA guideline" and its edition as "revision of 1
April 2020", and its verdicts are not provisional. Its analysis version SHALL be 2 and SHALL go
up with every change that could alter a verdict against this guideline, as ADR 0032 records.
Version 1 checked luminance flashes, red flashes and scene changes on SDR and HDR content and
counted every transition of moving content.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it counted the transitions of balanced motion

#### Scenario: The second analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names the NHK/JBA guideline, revision of 1 April 2020, analysis version 2,
  not provisional

### Requirement: A scene change is a strong transition on at least 80% of the frame

Rule 2 limits inversions and abrupt scene changes whose luminance change exceeds 20 percent. A
frame SHALL be a scene change when at least 80% of its pixels have a transition stronger than the
strength limit at that frame, in either direction. On SDR content the strength limit is 40 cd/m2,
with no condition on the darker state. A scene change SHALL count the transitions as detected,
before the motion test and the join of the flash analysis: it is a change of the whole picture
whatever its balance, as ADR 0140 records. The guideline gives no share of the frame. The 80% is an
interpretation, recorded in ADR 0050, and a result lists it as
`scene-change-on-most-of-the-frame`.

#### Scenario: 80 percent of a ten by ten frame

- **WHEN** 80 of 100 pixels change between black and white four times in turn within one second
- **THEN** each change is a scene change and the rule set fails
- **AND** with 79 pixels no change is a scene change and the rule set passes

#### Scenario: A frame without an exact 80 percent

- **WHEN** 40 of the 49 pixels of a seven by seven frame change in the same way
- **THEN** each change is a scene change
- **AND** with 39 pixels, where 80% are 39.2, none is

#### Scenario: A change of exactly 40 cd/m2

- **WHEN** a frame of 16-bit sRGB content changes between grey 407 and grey 31,789, exactly 40
  cd/m2 apart
- **THEN** no change is a scene change
- **AND** between grey 522 and grey 31,799, one unit further apart, each change is one

#### Scenario: Transitions of balanced motion in a scene change

- **WHEN** 60% of a frame of 480 by 270 pixels changes between dark and bright four times in
  turn within one second, and in the rest one pixel in four changes with it and one in four
  against it, which the motion test drops
- **THEN** each change is a scene change on 80% of the frame and the rule set fails
- **AND** with two columns fewer in the rest, 79.6% of the frame, the rule set passes
