## MODIFIED Requirements

### Requirement: On HDR content a transition is 20 cd/m2 or an eighth of a bright darker state

Under the reading for HDR content, a change SHALL count as a transition when the darker state is
below 160 cd/m2 and the brighter state exceeds it by 20 cd/m2 or more, or when the darker state
is 160 cd/m2 or more and the change is more than 1/8 of the darker state. An eighth of the darker
state is a Michelson contrast of 1/17, so the critical difference equals the one of ITU-R
BT.1702-3 for HDR content.

#### Scenario: PQ, 20 cd/m2 above black

- **WHEN** half of a frame of 10-bit PQ content changes seven times within one second between
  code value 64 and code value 377, which is 20.07 cd/m2
- **THEN** the rule set passes with a warning
- **AND** with code value 376, 19.80 cd/m2, it passes without one

#### Scenario: PQ, an eighth of 1,000 cd/m2

- **WHEN** the darker code value is 723, which is 1,004.19 cd/m2, and the brighter one 735,
  1,138.60 cd/m2, more than the 1,129.72 that are an eighth above the darker state
- **THEN** the rule set passes with a warning
- **AND** with code value 734, 1,126.75 cd/m2, it passes without one, although the change is
  122.56 cd/m2

#### Scenario: PQ, exactly an eighth at exactly 160 cd/m2

- **WHEN** half of a frame of 10-bit narrow-range PQ content in BT.2020 primaries flashes between
  the colours (398, 495, 768), exactly 160 cd/m2, and (516, 576, 545), exactly 180 cd/m2
- **THEN** no change is a transition
- **AND** between (451, 578, 348) and (570, 550, 624), each one unit of 1/65,536 cd/m2 darker,
  each change is one, because the darker state is below 160 cd/m2 and the change is 20 cd/m2

#### Scenario: HLG, 20 cd/m2 above black

- **WHEN** half of a frame of 10-bit HLG content changes seven times within one second between
  code value 64 and code value 362, which is 20.12 cd/m2
- **THEN** the rule set passes with a warning
- **AND** with code value 361, 19.96 cd/m2, it passes without one

#### Scenario: HLG, an eighth of a bright darker state

- **WHEN** the darker code value is 800, which is 356.30 cd/m2, and the brighter one 817, 403.05
  cd/m2, more than the 400.84 that are an eighth above the darker state
- **THEN** the rule set passes with a warning
- **AND** with code value 816, 400.13 cd/m2, it passes without one

#### Scenario: Stages shared with ITU-R BT.1702-3

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline
- **THEN** one detection stage finds the luminance transitions of both
