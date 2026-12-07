## MODIFIED Requirements

### Requirement: HDR content gets the HDR limits of ITU-R BT.1702-3

The annex has no rule for HDR content. For PQ and HLG content the rule set SHALL count a change
of 20 cd/m2 or more with the darker state below 160 cd/m2 as a transition, the limit of paragraph 3.
With the darker state at 160 cd/m2 or more, a change SHALL be a transition when its Michelson
contrast is more than 1/17, the limit of ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1. This is
an interpretation recorded in ADR 0333.

#### Scenario: PQ, 20 cd/m2 above black

- **WHEN** 10-bit PQ content flashes between black and grey 377, 20.07 cd/m2
- **THEN** each change is a transition, and with grey 376, 19.80 cd/m2, none is

#### Scenario: HLG, 20 cd/m2 above a darker state below 160 cd/m2

- **WHEN** 10-bit HLG content flashes between grey 616, 100.29 cd/m2, and grey 644, 120.36 cd/m2
- **THEN** each change is a transition, and with grey 643, 119.57 cd/m2, none is

#### Scenario: PQ, a contrast on both sides of 1/17 at 1,000 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 723, 1,004.19 cd/m2, and grey 735,
  1,138.60 cd/m2, a Michelson contrast of 0.0627
- **THEN** each change is a transition, and with grey 734, 1,126.75 cd/m2, a contrast of 0.0575,
  none is

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit narrow-range PQ content in BT.2020 primaries flashes between (398, 495, 768),
  exactly 160 cd/m2, and (516, 576, 545), exactly 180 cd/m2
- **THEN** no change is a transition

#### Scenario: A bright PQ flash

- **WHEN** 10-bit PQ content changes over the whole frame between grey 571, 199.30 cd/m2, and
  grey 723, 1,004.19 cd/m2, every two frames at 25 frames per second for two seconds
- **THEN** the video fails for luminance flashes

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `hdr-limits-from-itu-r` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`
