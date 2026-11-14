# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "ITU-R BT.1702-3" and its edition as "11/2023", and its
verdicts are not provisional. Its analysis version SHALL be 3 and SHALL go up with every change
that could alter a verdict against this standard, as ADR 0032 records. Version 1 checked
luminance flashes only. Version 2 checked luminance and red flashes on SDR content only.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers luminance flashes only

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** it covers SDR content only

#### Scenario: The third analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names ITU-R BT.1702-3, edition 11/2023, analysis version 3, not provisional

## ADDED Requirements

### Requirement: Bright states of HDR content need a Michelson contrast of more than 1/17

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, a change in PQ or HLG content SHALL count
as a transition when the darker state is below 160 cd/m2 and the brighter state exceeds it by
20 cd/m2 or more, or when the darker state is 160 cd/m2 or more and the Michelson contrast of the
two states is more than 1/17: `17 * (hi - lo) > hi + lo` in units of 1/65,536 cd/m2. A contrast
of exactly 1/17 SHALL be no transition. The boundary is recorded in ADR 0052.

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit PQ content flashes between (624, 505, 435), exactly 160 cd/m2, and (516, 576,
  545), exactly 180 cd/m2
- **THEN** no change is a transition

#### Scenario: PQ, one unit below 160 cd/m2

- **WHEN** 10-bit PQ content flashes between (451, 578, 348), one unit below 160 cd/m2, and (570,
  550, 624), exactly 20 cd/m2 brighter
- **THEN** each change is a transition

#### Scenario: PQ, a contrast above 1/17 at 1,000 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 723, 1,004.19 cd/m2, and grey 735, a contrast of
  0.0627
- **THEN** each change is a transition, and with grey 734, a contrast of 0.0575, none is

#### Scenario: HLG, the darker state on both sides of 160 cd/m2

- **WHEN** 10-bit HLG content flashes between grey 706, 183.06 cd/m2, and grey 686, 159.57 cd/m2,
  or grey 687, 160.66 cd/m2
- **THEN** each change is a transition with either darker state: 23.49 cd/m2 below 160 cd/m2 and
  a contrast of 0.0652 above it

#### Scenario: HLG, a contrast of exactly 1/17 above 160 cd/m2

- **WHEN** 10-bit HLG content flashes between (648, 697, 710), 160.001 cd/m2, and (712, 706,
  617), exactly 9/8 of it
- **THEN** no change is a transition

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`
