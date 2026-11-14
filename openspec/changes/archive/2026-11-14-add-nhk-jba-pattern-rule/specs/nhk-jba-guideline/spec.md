# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "NHK/JBA guideline" and its edition as "revision of 1
April 2020", and its verdicts are not provisional. Its analysis version SHALL be 2 and SHALL go
up with every change that could alter a verdict against this guideline, as ADR 0032 records.
Version 1 checked luminance flashes, red flashes and scene changes on SDR and HDR content, and
no regular pattern.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers flashes and scene changes only, and no regular pattern

#### Scenario: The second analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names the NHK/JBA guideline, revision of 1 April 2020, analysis version 2,
  not provisional

## ADDED Requirements

### Requirement: Regular patterns over ITU-R's area limits break rule 3

Under rule 3 of the NHK/JBA guideline, with the numbers of ITU-R BT.1702-3 as ADR 0093 records,
a regular pattern SHALL fail when it has six or more light-dark pairs of stripes and has been on
screen for 0.5 s or longer. A stationary pattern SHALL fail over 40% of the frame and a changing
one over 25%. Stripes SHALL count when they differ by the guideline's flash critical difference.
The pattern-analysis capability says which stripes count.

#### Scenario: Still stripes over the whole frame

- **WHEN** still upright stripes with a period of 20 pixels fill the frame for 16 frames at 30
  frames per second
- **THEN** the video fails with one stationary pattern failure under the clause "rule 3, with
  the numbers of ITU-R BT.1702-3", and the result lists the interpretation
  `nhk-jba-pattern-numbers-from-itu-r`

#### Scenario: Exactly 40% and just over

- **WHEN** still upright stripes with a period of 20 pixels cover 1,024 by 810 pixels of a 1920
  by 1080 frame, exactly 40%, or 1,025 by 810, 40.04%
- **THEN** the first passes and the second fails

#### Scenario: A pattern that reverses its contrast

- **WHEN** stripes that reverse their contrast every 8 frames cover 648 by 800 pixels, exactly
  25%, or 649 by 800, 25.04%
- **THEN** the first passes and the second fails

#### Scenario: SDR video on a BT.1886 display

- **WHEN** 8-bit SDR video stripes alternate between code values 16 and 99, 19.49 cd/m2 apart on
  a BT.1886 display, or 16 and 100, 20.06 cd/m2 apart
- **THEN** the first passes and the second fails

#### Scenario: Bright SDR video stripes

- **WHEN** 8-bit SDR video stripes alternate between code value 216, 160.86 cd/m2 on a BT.1886
  display, and code value 235 over the whole frame
- **THEN** the video fails under NHK/JBA and passes under ITU-R BT.1702-3, Ofcom and ISO
  9241-391

#### Scenario: Bright HDR stripes need a contrast of more than 1/17

- **WHEN** 10-bit PQ stripes alternate between grey 723, 1,004.19 cd/m2, and grey 735, a
  Michelson contrast of 0.0627, over the whole frame
- **THEN** the video fails, and between grey 723 and grey 734, a contrast of 0.0575, it passes,
  as under ITU-R BT.1702-3

#### Scenario: Half a second

- **WHEN** stripes over 50.4% of a frame at 30 frames per second are shown for 14 frames, then
  black
- **THEN** the video passes with the warning for a short pattern, and shown for 15 frames it
  fails
