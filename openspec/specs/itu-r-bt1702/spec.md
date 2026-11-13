# itu-r-bt1702 Specification

## Purpose
The limits of ITU-R BT.1702-3 (11/2023) that psecheck checks a video against, and the display the
rule set assumes. Today these are the limits for luminance flashes on SDR content.

## Requirements

### Requirement: A luminance transition is a change of 20 cd/m2 or more below 160 cd/m2

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, a change in screen luminance SHALL count
as a transition on SDR content when the brighter state exceeds the darker one by 20 cd/m2 or more
and the darker state is below 160 cd/m2. Luminance is compared in units of 1/65,536 cd/m2.

#### Scenario: A change of exactly 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, which are 929
  and 1,311,649 units, exactly 20 cd/m2 apart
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

### Requirement: More than three flashes within any one second break the limit

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, a pixel SHALL belong to the flash area
when it has more than three flashes, counted as more than six transitions, within any one second.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

### Requirement: The flash area may cover no more than 25% of the frame

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, the rule set SHALL fail at a frame when
the flash area is more than 25% of the pixels of the frame. An area of exactly 25% passes.

#### Scenario: Exactly 25% of a 1920 by 1080 frame

- **WHEN** 518,400 of the 2,073,600 pixels have seven transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 518,401 pixels have seven transitions within one second
- **THEN** the rule set fails, and the failure names Annex 1, Guideline 1

### Requirement: The pacing allowances follow from the count

ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1 accepts flashes whose leading edges are 360 ms
or more apart at 50 Hz and 334 ms or more at 60 Hz. psecheck SHALL have no separate test for
this: such flashes never put seven transitions within one second. This is an interpretation,
recorded in ADR 0044.

#### Scenario: Leading edges 360 ms apart at 50 frames per second

- **WHEN** six flashes have leading edges 18 frames apart at 50 frames per second, 360 ms
- **THEN** the rule set passes
- **AND** it still passes at 17 frames, 340 ms, and fails at 16 frames, 320 ms

#### Scenario: Leading edges 334 ms apart at 60 frames per second

- **WHEN** six flashes have leading edges 21 frames apart at 60 frames per second, 350 ms, the
  first whole number of frames at or above 334 ms
- **THEN** the rule set passes
- **AND** it still passes at 20 frames, 333.3 ms, and fails at 19 frames, 316.7 ms

#### Scenario: Leading edges 334 ms and 333 ms apart

- **WHEN** six flashes have leading edges 334 frames apart at 1,000 frames per second, 334 ms
- **THEN** the rule set passes
- **AND** at 333 frames, 333 ms, it fails, because seven transitions then span 999 ms

### Requirement: SDR video is measured on a BT.1886 display

For SDR video, the rule set SHALL use the BT.1886 photometric model with white at 200 cd/m2, as
ITU-R BT.1702-3 (11/2023), Annex 2, Table 1 does. This is an interpretation, recorded in ADR 0042.

#### Scenario: 10-bit code value 400

- **WHEN** a frame of 10-bit narrow-range SDR video flashes between code value 64 and code value
  400, which is 20.06 cd/m2
- **THEN** each change is a transition
- **AND** with code value 399, 19.91 cd/m2, none is

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "ITU-R BT.1702-3" and its edition as "11/2023", and its
verdicts are not provisional. Its analysis version SHALL be 1 and SHALL go up with every change
that could alter a verdict against this standard, as ADR 0032 records.

#### Scenario: The first analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names ITU-R BT.1702-3, edition 11/2023, analysis version 1, not provisional
