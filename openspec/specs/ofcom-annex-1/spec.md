# ofcom-annex-1 Specification

## Purpose
The limits of Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017) that psecheck
checks a video against, and the display the rule set assumes. Today these are the limits for
luminance flashes on SDR content.

## Requirements

### Requirement: A luminance transition is a change of 20 cd/m2 or more below 160 cd/m2

Under Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3, a change
in screen luminance SHALL count as a transition when the brighter state exceeds the darker one by
20 cd/m2 or more and the darker state is below 160 cd/m2. Luminance is compared in units of
1/65,536 cd/m2.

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

### Requirement: More than three flashes within any one second break the limit

Under Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1, a
pixel SHALL belong to the flash area when it has more than three flashes, counted as more than
six transitions, within any one-second period.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

### Requirement: The flash area may cover no more than one quarter of the frame

Under Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1, the
rule set SHALL fail at a frame when the flash area is more than one quarter of the pixels of the
frame. An area of exactly one quarter passes.

#### Scenario: Exactly a quarter of a 1920 by 1080 frame

- **WHEN** 518,400 of the 2,073,600 pixels have seven transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 518,401 pixels have seven transitions within one second
- **THEN** the rule set fails, and the failure names Annex 1, paragraph 3.1.1

### Requirement: The nine-frame allowance follows from the count

Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1 accepts
flashes whose leading edges are 9 frames or more apart. psecheck SHALL read this as 9 frames at
the 25 frames per second of the United Kingdom, 360 ms, and SHALL have no separate test for it:
such flashes never put seven transitions within one second. This is an interpretation, recorded
in ADR 0044.

#### Scenario: Nine frames at 25 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 25 frames per second, 360 ms
- **THEN** the rule set passes

#### Scenario: Eight frames at 25 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 25 frames per second, 320 ms
- **THEN** the rule set fails

### Requirement: SDR video is measured with the curve of Ofcom's voltage table

For SDR video, the rule set SHALL use the photometric model fitted to the voltage table of the
annex, with white at 200 cd/m2. This is an interpretation, recorded in ADR 0042.

#### Scenario: 8-bit code value 90

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 16 and code value
  90, which is 20.47 cd/m2 above black
- **THEN** each change is a transition
- **AND** with code value 89, 19.91 cd/m2 above black, none is

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "Ofcom Guidance Notes, Section 2, Annex 1" and its edition
as the issue of 18 July 2017, and its verdicts are not provisional. Its analysis version SHALL be
1 and SHALL go up with every change that could alter a verdict against this standard, as ADR 0032
records.

#### Scenario: The first analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names Ofcom Guidance Notes, Section 2, Annex 1, the issue of 18 July 2017,
  analysis version 1, not provisional
