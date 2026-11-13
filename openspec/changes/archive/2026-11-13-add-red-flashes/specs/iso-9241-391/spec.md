# Spec Delta

## ADDED Requirements

### Requirement: A red transition needs a chromaticity distance of more than 0.2

Under ISO 9241-391, 5.2.3 of the 2014 draft, a change SHALL be a red transition when exactly one
of the two colours is a saturated red and they are more than 0.2 apart on the CIE 1976 u'v'
diagram. The number is the standard's own, so a result lists no interpretation for it. A distance
of exactly 0.2 would not be far enough.

#### Scenario: The nearest distance above 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (197, 96, 37), a saturated red, and
  (194, 66, 217), which are 171,798,692 square units apart and differ by 0.01 cd/m2
- **THEN** each change is a red transition

#### Scenario: The nearest distance below 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (210, 96, 56), a saturated red, and
  (197, 73, 230), which are 171,798,688 square units apart
- **THEN** no change is a red transition

### Requirement: More than three red flashes within any one second break the limit

Under ISO 9241-391, 5.2.3 of the 2014 draft, a pixel SHALL belong to the red flash area when it
has more than three red flashes, counted as more than six red transitions, within any one
second. Red transitions are counted apart from luminance transitions.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names 5.2.3

#### Scenario: The seventh red transition exactly one second after the first

- **WHEN** the whole frame has a red transition every five frames at 30 frames per second
- **THEN** the rule set passes
- **AND** with the seventh 29 frames after the first, it fails

### Requirement: The red flash area may cover no more than one quarter of the frame

Under ISO 9241-391, 5.2.3 of the 2014 draft, the rule set SHALL fail at a frame when the red
flash area is more than one quarter of the pixels of the frame. An area of exactly one quarter
passes.

#### Scenario: Exactly one quarter of an eight by eight frame

- **WHEN** 16 of the 64 pixels have seven red transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 17 pixels have seven red transitions within one second
- **THEN** the rule set fails

### Requirement: Fast red flashes merge like fast luminance flashes

Red transitions SHALL merge under the rule for flashes at 65 per second or faster, as luminance
transitions do.

#### Scenario: Red and grey frames in turn at 144 frames per second

- **WHEN** a video at 144 frames per second changes between the red primary and grey 127 at
  every frame for a second and a half
- **THEN** ISO 9241-391 passes and lists the interpretation `fast-flashes-merge`
- **AND** ITU-R BT.1702-3 and Ofcom fail

### Requirement: Red in SDR video is measured with the curve of Ofcom's voltage table

For SDR video, the red share and the chromaticity SHALL come from the light of the photometric
model that the rule set uses for luminance, where video black gives some light.

#### Scenario: A dark red one code value below a saturated red

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between (25, 16, 16), which has a red
  share of 0.7917 with this curve, and (16, 30, 30)
- **THEN** no change is a red transition

#### Scenario: One code value more

- **WHEN** the frame flashes between (26, 16, 16), which has a red share of 0.8142, and
  (16, 30, 30), which is 0.2100 away
- **THEN** each change is a red transition

#### Scenario: A dark red against video black

- **WHEN** the frame flashes between (26, 16, 16) and (16, 16, 16), which gives light with this
  curve and is 0.1543 away
- **THEN** no change is a red transition
- **AND** with (40, 16, 16), which is 0.2241 from video black, each change is one

## MODIFIED Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional

The rule set SHALL name its standard as "ISO 9241-391", state that its limits come from the 2014
draft, and mark every verdict as provisional. Its analysis version SHALL be 2 and SHALL go up with
every change that could alter a verdict against this standard, as ADR 0032 records. Version 1
checked luminance flashes only.

#### Scenario: The provisional flag

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** only the result of ISO 9241-391 is provisional
