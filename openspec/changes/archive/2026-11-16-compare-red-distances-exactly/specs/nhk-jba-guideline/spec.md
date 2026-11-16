## MODIFIED Requirements

### Requirement: HDR content is measured at the peaks of note 1

Note 1 of the guideline sets the nominal peak of an HLG signal to 1,000 cd/m2 and of a PQ signal
to 10,000 cd/m2. The rule set SHALL measure PQ content at the luminance the PQ curve codes and
HLG content on a display with its peak at 1,000 cd/m2, as ITU-R BT.1702-3 does, and a result
SHALL name that photometric model. Red flashes on PQ and HLG content SHALL fail as on SDR
content, without a relaxed tier.

#### Scenario: The interpretations of a verdict on PQ content

- **WHEN** PQ content is analysed against the rule set
- **THEN** the result names the PQ model and lists `pq-at-its-absolute-luminance` first and
  `hdr-reading-for-pq-and-hlg-content` second, and it does not list
  `percentages-are-shares-of-the-sdr-peak`

#### Scenario: The interpretations of a verdict on HLG content

- **WHEN** HLG content is analysed against the rule set
- **THEN** the result names the HLG model and lists `hlg-on-a-1000-cd-m2-display` first and
  `hdr-reading-for-pq-and-hlg-content` second

#### Scenario: Red flashes of PQ content

- **WHEN** half of a frame of 10-bit PQ content in BT.2020 primaries changes seven times within
  one second between the saturated red (600, 300, 300) and (544, 457, 311), 0.20000012 away on the
  u'v' diagram and within 8 cd/m2 of the red
- **THEN** the rule set fails for red flashes
- **AND** with (552, 466, 211), 0.19999989 away, it passes without a warning
