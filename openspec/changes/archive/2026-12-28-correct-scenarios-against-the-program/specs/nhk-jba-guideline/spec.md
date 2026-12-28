## MODIFIED Requirements

### Requirement: PQ and HLG content gets the guideline's reading for HDR content

The guideline restates its limits for HDR video that contains regions above 200 cd/m2. The rule
set SHALL apply that reading to PQ and HLG content once one pixel of a frame it measures goes
above 200 cd/m2, and the limits for SDR content to all other content. One pixel counts as a
region. This is an interpretation, recorded in ADRs 0050 and 0211, and a result that used the
reading for HDR content lists it as `hdr-reading-for-pq-and-hlg-content`.

#### Scenario: What a result on PQ content lists

- **WHEN** a video with the PQ transfer function and a pixel above 200 cd/m2 is analysed
- **THEN** the result lists `hdr-reading-for-pq-and-hlg-content`
- **AND** it does not list `percentages-are-shares-of-the-sdr-peak`, which a result on sRGB
  content or SDR video lists

#### Scenario: PQ content up to 200 cd/m2

- **WHEN** half of a frame of 10-bit PQ content changes seven times within one second between
  code value 561, 178.61 cd/m2, and code value 571, 199.30 cd/m2, and no pixel goes above 200
  cd/m2
- **THEN** each change is a transition, 20 cd/m2 or more, and the rule set passes with a warning
- **AND** with one pixel at code value 940 throughout, no change is one, because it is not more
  than 1/8 of the darker state

#### Scenario: HLG content up to 200 cd/m2

- **WHEN** half of a frame of 10-bit HLG content changes seven times within one second between
  code value 698, 173.23 cd/m2, and code value 714, 193.49 cd/m2, and no pixel goes above 200
  cd/m2
- **THEN** the rule set passes with a warning
- **AND** with one pixel at code value 720, 201.74 cd/m2, throughout, it passes without one

#### Scenario: A pixel of exactly 200 cd/m2

- **WHEN** the same PQ flashing has one pixel at (594, 569, 324), exactly 200 cd/m2, throughout
- **THEN** the rule set passes with a warning
- **AND** with the pixel at (679, 381, 617), one unit of 1/65,536 cd/m2 brighter, it passes
  without one

#### Scenario: HLG colours nearest to 200 cd/m2

- **WHEN** the same HLG flashing has one pixel at (69, 778, 643), 13,107,198 units, throughout
- **THEN** the rule set passes with a warning
- **AND** with the pixel at (131, 767, 803), 13,107,202 units, it passes without one; no 10-bit
  HLG colour is exactly 200 cd/m2

#### Scenario: A bright pixel long before a time range

- **WHEN** a PQ video shows a pixel at code value 940 in its first second only and the flashing
  between code values 561 and 571 from 8 s on, and the analysis is limited to a range from 8 s
- **THEN** the rule set passes without a warning, as it does for the whole video, because the
  analysis reads from the first frame

#### Scenario: A change that ends above 200 cd/m2

- **WHEN** half of a frame of 10-bit PQ content changes seven times within one second between
  code value 562, 180.58 cd/m2, and code value 572, 201.49 cd/m2
- **THEN** no change is a transition, because the brighter state brings the reading for HDR
  content

#### Scenario: Below a darker state of 160 cd/m2

- **WHEN** the darker code value is 551, 159.97 cd/m2, and the brighter one 562, 20.61 cd/m2
  above it
- **THEN** the rule set passes with a warning whether or not a pixel goes above 200 cd/m2

#### Scenario: A bright pixel in the last frame only

- **WHEN** the PQ flashing between code values 561 and 571 is followed by a frame with one pixel
  at code value 940
- **THEN** the rule set passes without a warning, as it would had the pixel shown from the start
