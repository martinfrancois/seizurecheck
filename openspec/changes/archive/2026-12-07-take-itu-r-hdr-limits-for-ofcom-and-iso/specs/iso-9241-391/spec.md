## ADDED Requirements

### Requirement: HDR content gets the HDR limits of ITU-R BT.1702-3

The 2014 draft has no rule for HDR content. For PQ and HLG content the rule set SHALL count a change
of 20 cd/m2 or more with the darker state below 160 cd/m2 as a transition, the limit of 5.2.1.
With the darker state at 160 cd/m2 or more, a change SHALL be a transition when its Michelson
contrast is more than 1/17, the limit of ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1. This is
an interpretation recorded in ADR 0333.

#### Scenario: HLG, 20 cd/m2 above black

- **WHEN** 10-bit HLG content flashes between black and grey 362, 20.12 cd/m2
- **THEN** each change is a transition, and with grey 361, 19.96 cd/m2, none is

#### Scenario: PQ at 12 bit, 20 cd/m2 above black

- **WHEN** 12-bit PQ content flashes between black and grey 1507, 20.0019 cd/m2
- **THEN** each change is a transition, and with grey 1506, 19.94 cd/m2, none is

#### Scenario: HLG, a contrast on both sides of 1/17 near the peak

- **WHEN** 10-bit HLG content flashes between grey 920, 861.28 cd/m2, and grey 936,
  970.54 cd/m2, a Michelson contrast of 0.0596
- **THEN** each change is a transition, and with grey 935, 963.31 cd/m2, a contrast of 0.0559,
  none is

#### Scenario: HLG, a contrast of exactly 1/17 above 160 cd/m2

- **WHEN** 10-bit HLG content flashes between (648, 697, 710), 160.001 cd/m2, and
  (712, 706, 617), exactly 9/8 of it
- **THEN** no change is a transition

#### Scenario: A bright HLG flash

- **WHEN** 10-bit HLG content changes over the whole frame between grey 720, 201.74 cd/m2, and
  grey 940, 1,000 cd/m2, every two frames at 25 frames per second for two seconds
- **THEN** the video fails for luminance flashes

#### Scenario: Bright HDR stripes need a contrast of more than 1/17

- **WHEN** upright 10-bit HLG stripes with a period of 20 pixels alternate between grey 920 and
  grey 936 over the whole frame of 1920 by 1080, still for 16 frames at 30 frames per second
- **THEN** the video fails, and with grey 935 it passes

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `hdr-limits-from-itu-r` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`

## REMOVED Requirements

### Requirement: HDR content gets the SDR limits on its displayed luminance
