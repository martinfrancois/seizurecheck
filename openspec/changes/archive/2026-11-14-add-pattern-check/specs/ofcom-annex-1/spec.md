# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "Ofcom Guidance Notes, Section 2, Annex 1" and its edition
as the issue of 18 July 2017, and its verdicts are not provisional. Its analysis version SHALL be
4 and SHALL go up with every change that could alter a verdict against this standard, as ADR 0032
records. Version 1 checked luminance flashes only. Version 2 checked luminance and red flashes on
SDR content only. Version 3 checked flashes only.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers luminance flashes only

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** it covers SDR content only

#### Scenario: The third analysis version

- **WHEN** a result names analysis version 3
- **THEN** it covers flashes only, and no regular pattern

#### Scenario: The fourth analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names Ofcom Guidance Notes, Section 2, Annex 1, the issue of 18 July 2017,
  analysis version 4, not provisional

## ADDED Requirements

### Requirement: Regular patterns over the area limit break the limit

Under the Ofcom Guidance Notes, Section 2, Annex 1, paragraphs 5 and 5.1, a regular pattern
SHALL fail when it has more than five light-dark pairs of stripes and has been on screen for
0.5 s or longer. A stationary pattern SHALL fail over 40% of the frame and a changing one over
25%, and the pixels of changing tiles count toward the 40% too. The pattern-analysis capability says which stripes count.

#### Scenario: Exactly 40% and just over

- **WHEN** still upright stripes with a period of 20 pixels cover 1,024 by 810 pixels of a 1920
  by 1080 frame, exactly 40%, or 1,025 by 810, 40.04%
- **THEN** the first passes and the second fails

#### Scenario: A pattern that reverses its contrast

- **WHEN** stripes that reverse their contrast every 8 frames cover 648 by 800 pixels, exactly
  25%, or 649 by 800, 25.04%
- **THEN** the first passes and the second fails

#### Scenario: Half a second

- **WHEN** stripes over 50.4% of a frame at 30 frames per second are shown for 14 frames, then
  black
- **THEN** the video passes, and shown for 15 frames it fails

#### Scenario: Bright HDR stripes are no pattern

- **WHEN** 10-bit PQ stripes alternate between grey 723, 1,004.19 cd/m2, and grey 735, a
  Michelson contrast of 0.0627, over the whole frame
- **THEN** the video passes, because the SDR limits apply to the displayed luminance

#### Scenario: SDR video on Ofcom's table

- **WHEN** 8-bit SDR video stripes alternate between code values 16 and 89, 19.91 cd/m2 apart on
  Ofcom's table, or 16 and 90, 20.47 cd/m2 apart
- **THEN** the first passes and the second fails
