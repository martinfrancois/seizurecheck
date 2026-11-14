# Spec Delta

## MODIFIED Requirements

### Requirement: One rule set covers WCAG 2.0, 2.1 and 2.2

The rule set SHALL name its standard as "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1" and SHALL
say that it follows the text of WCAG 2.2 with the current definition of a red flash. Its verdicts
SHALL not be provisional. Its analysis version SHALL be 2 and SHALL go up with every change that
could alter a verdict against this criterion, as ADR 0032 records. Version 1 checked SDR content
only. The single choice is recorded in ADR 0010.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against WCAG 2.3.1
- **THEN** the result names WCAG 2.0, 2.1 and 2.2, analysis version 2, and is not provisional

## ADDED Requirements

### Requirement: HDR content gets the limits of the Understanding page

For PQ and HLG content the rule set SHALL use the limits the Understanding page for 2.3.1 takes
from ITU-R BT.1702: a change of 20 cd/m2 or more with the darker state below 160 cd/m2 is a
transition, and with the darker state at 160 cd/m2 or more a Michelson contrast of 1/17 or
greater, as the page words it: `17 * (hi - lo) >= hi + lo` in units of 1/65,536 cd/m2. This is an
interpretation, recorded in ADR 0042.

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit PQ content flashes between (624, 505, 435), exactly 160 cd/m2, and (516, 576,
  545), exactly 180 cd/m2
- **THEN** each change is a transition, where ITU-R BT.1702-3 counts none

#### Scenario: PQ, a contrast below 1/17 between bright states

- **WHEN** 10-bit PQ content flashes between grey 633, 388.83 cd/m2, and grey 643, 432.47 cd/m2,
  43.64 cd/m2 apart at a contrast of 0.0531
- **THEN** no change is a transition

#### Scenario: HLG, a contrast on both sides of 1/17 near the peak

- **WHEN** 10-bit HLG content flashes between grey 920, 861.28 cd/m2, and grey 936, a contrast of
  0.0596
- **THEN** each change is a transition, and with grey 935, a contrast of 0.0559, none is

#### Scenario: HLG, a contrast of exactly 1/17 above 160 cd/m2

- **WHEN** 10-bit HLG content flashes between (648, 697, 710), 160.001 cd/m2, and (712, 706,
  617), exactly 9/8 of it
- **THEN** each change is a transition

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `hdr-limits-of-the-understanding-page` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`
