# Spec Delta

## ADDED Requirements

### Requirement: A red transition needs a chromaticity distance of more than 0.2

ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1 calls a transition to or from a saturated red
potentially harmful and gives no number for it. The rule set SHALL use the definition of ISO
9241-391: exactly one of the two colours is a saturated red and they are more than 0.2 apart on
the CIE 1976 u'v' diagram. This is an interpretation, recorded in ADR 0016, and a result lists it
as `red-flash-by-the-iso-definition`.

#### Scenario: The nearest distance above 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (197, 96, 37), a saturated red, and
  (194, 66, 217), which are 171,798,692 square units apart and differ by 0.01 cd/m2
- **THEN** each change is a red transition

#### Scenario: The nearest distance below 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (210, 96, 56), a saturated red, and
  (197, 73, 230), which are 171,798,688 square units apart
- **THEN** no change is a red transition

### Requirement: More than three red flashes within any one second break the limit

ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1 names a transition to or from a saturated red
next to the luminance flash and gives it no limits of its own. A pixel SHALL belong to the red
flash area when it has more than three red flashes, counted as more than six red transitions,
within any one second. Red transitions are counted apart from luminance transitions. This is an
interpretation, recorded in ADR 0048.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names Annex 1, Guideline 1

#### Scenario: The seventh red transition exactly one second after the first

- **WHEN** the whole frame has a red transition every five frames at 30 frames per second
- **THEN** the rule set passes
- **AND** with the seventh 29 frames after the first, it fails

### Requirement: The red flash area may cover no more than 25% of the frame

The rule set SHALL fail at a frame when the red flash area is more than 25% of the pixels of
the frame, the area limit of Annex 1, Guideline 1 for luminance flashes. An area of exactly 25%
passes.

#### Scenario: Exactly 25% of an eight by eight frame

- **WHEN** 16 of the 64 pixels have seven red transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 17 pixels have seven red transitions within one second
- **THEN** the rule set fails

### Requirement: Red in SDR video is measured on the BT.1886 display

For SDR video, the red share and the chromaticity SHALL come from the light of the BT.1886
photometric model that the rule set uses for luminance, where video black gives no light.

#### Scenario: A dark red against a dark cyan

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between (25, 16, 16) and
  (16, 30, 30)
- **THEN** each change is a red transition: the first colour has a red share of 1 on this
  display and the two are 0.3195 apart

#### Scenario: A dark red against video black

- **WHEN** the frame flashes between (26, 16, 16) and (16, 16, 16)
- **THEN** each change is a red transition, because video black gives no light on this display

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "ITU-R BT.1702-3" and its edition as "11/2023", and its
verdicts are not provisional. Its analysis version SHALL be 2 and SHALL go up with every change
that could alter a verdict against this standard, as ADR 0032 records. Version 1 checked
luminance flashes only.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers luminance flashes only

#### Scenario: The second analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names ITU-R BT.1702-3, edition 11/2023, analysis version 2, not provisional
