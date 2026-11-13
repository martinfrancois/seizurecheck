# iso-9241-391 Specification

## Purpose
The limits of ISO 9241-391 that psecheck checks a video against. Its verdicts are provisional:
the limits come from the 2014 draft and secondary sources, because the published text of 2016 has
not been read. Today these are the limits for luminance flashes on SDR content.

## Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional

The rule set SHALL name its standard as "ISO 9241-391", state that its limits come from the 2014
draft, and mark every verdict as provisional. Its analysis version SHALL be 1 and SHALL go up with
every change that could alter a verdict against this standard, as ADR 0032 records.

#### Scenario: The provisional flag

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** only the result of ISO 9241-391 is provisional

### Requirement: A luminance transition is a change of 20 cd/m2 or more below 160 cd/m2

Under ISO 9241-391, clause 5.2.1 i of the 2014 draft, a change in screen luminance SHALL count as
a transition when the brighter state exceeds the darker one by at least 20 cd/m2 and the darker
state is below 160 cd/m2. Luminance is compared in units of 1/65,536 cd/m2.

#### Scenario: A change of exactly 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, exactly
  20 cd/m2 apart
- **THEN** each change is a transition

#### Scenario: A change one unit below 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 14 and grey 22,886, which are
  1,310,719 units apart
- **THEN** no change is a transition

#### Scenario: A darker state one unit below 160 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between (59,557, 59,353, 59,353), one unit
  below 160 cd/m2, and white
- **THEN** each change is a transition

#### Scenario: A darker state of exactly 160 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between (60,084, 59,209, 59,209), exactly
  160 cd/m2, and white
- **THEN** no change is a transition

### Requirement: More than three flashes within one second break the limit

Under ISO 9241-391, clause 5.2.1 iii of the 2014 draft, a pixel SHALL belong to the flash area
when it has more than three flashes, counted as more than six transitions, within one second.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

### Requirement: Flashes at 65 per second or faster merge

ISO 9241-391, clause 5.2.1 iii of the 2014 draft, limits the rule to fewer than 65 flashes in the
second. psecheck SHALL read this as a merge: a run that starts 1/65 s or less after the newest run
of the same direction adds no run and moves that run to its own time. A verdict SHALL list this
interpretation only when a run merged. This is an interpretation, recorded in ADR 0047.

#### Scenario: Exactly 65 flashes per second

- **WHEN** the whole frame alternates between black and white at 130 frames per second, so that
  transitions in the same direction are exactly 1/65 s apart
- **THEN** the rule set passes

#### Scenario: Just under 65 flashes per second

- **WHEN** the whole frame alternates between black and white at 129 frames per second
- **THEN** the rule set fails

#### Scenario: A fast burst next to slower flashes

- **WHEN** the whole frame has six slow transitions and then a burst at 144 frames per second
  within the same second
- **THEN** the rule set fails, because the burst adds two transitions to the six

#### Scenario: A merged run stays among the newest runs

- **WHEN** the whole frame, at 240 frames per second, changes at the frames 1, 2, 4, 6, 60, 120,
  180, 242 and 243, so that the rise at frame 4 merges into the rise at frame 1 and the second
  before frame 243 holds the seven runs of the frames 4, 6, 60, 120, 180, 242 and 243
- **THEN** the rule set fails
- **AND** without the change at frame 243 it passes

### Requirement: The flash area may cover no more than one quarter of the frame

Under ISO 9241-391, clause 5.2.1 ii of the 2014 draft, the rule set SHALL fail at a frame when
the flash area is more than one quarter of the pixels of the frame. An area of exactly one
quarter passes.

#### Scenario: Exactly a quarter of a 1920 by 1080 frame

- **WHEN** 518,400 of the 2,073,600 pixels have seven transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 518,401 pixels have seven transitions within one second
- **THEN** the rule set fails, and the failure names clause 5.2.1

### Requirement: SDR video is measured with the curve of Ofcom's voltage table

For SDR video, the rule set SHALL use the photometric model fitted to Ofcom's voltage table, with
white at 200 cd/m2, because its limits and its screen are Ofcom's. This is an interpretation,
recorded in ADR 0042.

#### Scenario: 8-bit code value 90

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 16 and code value
  90, which is 20.47 cd/m2 above black
- **THEN** each change is a transition
- **AND** with code value 89, 19.91 cd/m2 above black, none is
