## ADDED Requirements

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

- **WHEN** 10-bit PQ content flashes between (624, 505, 435), exactly 160 cd/m2, and
  (516, 576, 545), exactly 180 cd/m2
- **THEN** no change is a transition

#### Scenario: A bright PQ flash

- **WHEN** 10-bit PQ content changes over the whole frame between grey 571, 199.30 cd/m2, and
  grey 723, 1,004.19 cd/m2, every two frames at 25 frames per second for two seconds
- **THEN** the video fails for luminance flashes

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `hdr-limits-from-itu-r` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`

### Requirement: A regular pattern over the area limit of paragraph 5.1 fails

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

#### Scenario: Bright HDR stripes need a contrast of more than 1/17

- **WHEN** upright 10-bit PQ stripes with a period of 20 pixels alternate between grey 723,
  1,004.19 cd/m2, and grey 735, a Michelson contrast of 0.0627, over the whole frame of 1920 by
  1080, still for 16 frames at 30 frames per second
- **THEN** the video fails, and with grey 734, a contrast of 0.0575, it passes

#### Scenario: SDR video on Ofcom's table

- **WHEN** 8-bit SDR video stripes alternate between code values 16 and 89, 19.91 cd/m2 apart on
  Ofcom's table, or 16 and 90, 20.47 cd/m2 apart
- **THEN** the first passes and the second fails

## REMOVED Requirements

### Requirement: HDR content gets the SDR limits on its displayed luminance

### Requirement: Regular patterns over the area limit break the limit
