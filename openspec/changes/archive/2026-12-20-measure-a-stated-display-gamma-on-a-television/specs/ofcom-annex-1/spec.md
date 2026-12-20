## ADDED Requirements

### Requirement: Content that states a display gamma of 2.8 is measured with the curve of Ofcom's voltage table

Footnote 1 of the annex assumes a gamma of 2.2 for its voltage table, and its table is the display
of this rule set for every SDR signal. For content that states a display gamma of 2.8, the rule set
SHALL use the photometric model fitted to that voltage table, with white at 200 cd/m2, as it does
for SDR video, SHALL measure the frames once, and SHALL list the interpretation
`gamma-2-8-content-on-the-ofcom-table`. This is an interpretation, recorded in ADR 0433.

#### Scenario: 8-bit code value 86

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.8
  changes between code value 0 and code value 86, which is 20.39 cd/m2 above black, on every
  frame at 10 frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails
- **AND** the entry names no other display and no failure names its display

#### Scenario: 8-bit code value 85

- **WHEN** the same frames change between code value 0 and code value 85
- **THEN** no change is a transition and the rule set passes
