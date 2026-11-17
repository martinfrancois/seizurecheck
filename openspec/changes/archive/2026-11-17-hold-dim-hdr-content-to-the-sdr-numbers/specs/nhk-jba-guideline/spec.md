## MODIFIED Requirements

### Requirement: The percentages of the guideline are shares of a 200 cd/m2 peak

The guideline states its luminance changes for SDR content as 10 and 20 percent and does not say
of what. The rule set SHALL read them as 20 and 40 cd/m2: the guideline's own reading for HDR
content puts those numbers in their place, and its note 1 sets the peak of an SDR signal to 200
cd/m2. This is an interpretation, recorded in ADR 0050, and a result that used the numbers for
SDR content lists it as `percentages-are-shares-of-the-sdr-peak`: on sRGB content, on SDR video,
and on PQ and HLG content with no pixel above 200 cd/m2.

#### Scenario: The limits in cd/m2

- **WHEN** a caller reads the limits of the rule set for SDR content
- **THEN** the critical difference is 20 cd/m2, and the strength limits of the relaxed tier and
  of scene changes are 40 cd/m2

### Requirement: PQ and HLG content gets the guideline's reading for HDR content

The guideline restates its limits for HDR video that contains regions above 200 cd/m2. The rule
set SHALL apply that reading to content with the PQ or the HLG transfer function when at least
one pixel of a frame it measures goes above 200 cd/m2, and the limits for SDR content to sRGB
content, SDR video, and PQ and HLG content with no pixel above 200 cd/m2. The rule set holds
that level in `RuleSet::hdr_numbers_above_cd_m2`, and a result says in `RuleSetResult::numbers`
which numbers it used. One pixel counts as a region, and the verdict is the one an analysis
would give that knew the brightest pixel from the first frame. Which content counts as HDR is an
interpretation, recorded in ADRs 0050 and 0211, and a result that used the reading for HDR
content lists it as `hdr-reading-for-pq-and-hlg-content`.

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

#### Scenario: A bright pixel outside a time range and its margins

- **WHEN** a PQ video shows a pixel at code value 940 in its first second only and the flashing
  between code values 561 and 571 from 8 s on, and the analysis is limited to a range from 8 s,
  whose margin before starts after that second
- **THEN** the rule set passes with a warning
- **AND** the analysis of the whole video passes without one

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

### Requirement: HDR content is measured at the peaks of note 1

Note 1 of the guideline sets the nominal peak of an HLG signal to 1,000 cd/m2 and of a PQ signal
to 10,000 cd/m2. The rule set SHALL measure PQ content at the luminance the PQ curve codes and
HLG content on a display with its peak at 1,000 cd/m2, as ITU-R BT.1702-3 does, and a result
SHALL name that photometric model. Red flashes on PQ and HLG content SHALL fail as on SDR
content, without a relaxed tier.

#### Scenario: The interpretations of a verdict on PQ content

- **WHEN** PQ content with a pixel above 200 cd/m2 is analysed against the rule set
- **THEN** the result names the PQ model and lists `pq-at-its-absolute-luminance` first and
  `hdr-reading-for-pq-and-hlg-content` second, and it does not list
  `percentages-are-shares-of-the-sdr-peak`
- **AND** without such a pixel it lists `pq-at-its-absolute-luminance` first and
  `percentages-are-shares-of-the-sdr-peak` second

#### Scenario: The interpretations of a verdict on HLG content

- **WHEN** HLG content with a pixel above 200 cd/m2 is analysed against the rule set
- **THEN** the result names the HLG model and lists `hlg-on-a-1000-cd-m2-display` first and
  `hdr-reading-for-pq-and-hlg-content` second
- **AND** without such a pixel it lists `hlg-on-a-1000-cd-m2-display` first and
  `percentages-are-shares-of-the-sdr-peak` second

#### Scenario: Red flashes of PQ content

- **WHEN** half of a frame of 10-bit PQ content in BT.2020 primaries changes seven times within
  one second between the saturated red (600, 300, 300) and (544, 457, 311), 0.20000012 away on the
  u'v' diagram and within 8 cd/m2 of the red
- **THEN** the rule set fails for red flashes
- **AND** with (552, 466, 211), 0.19999989 away, it passes without a warning
