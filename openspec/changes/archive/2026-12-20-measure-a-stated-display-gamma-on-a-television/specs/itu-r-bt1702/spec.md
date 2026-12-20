## ADDED Requirements

### Requirement: Content that states a display gamma of 2.8 is measured with a 2.8 power

ITU-R BT.1702-3 (11/2023), Annex 2, Table 1 names the BT.1886 display for SDR television. For
content that states a display gamma of 2.8, the rule set SHALL use the 2.8 power photometric model
with white at 200 cd/m2 and black at 0, and SHALL list the interpretation
`gamma-2-8-content-on-a-gamma-2-8-display`. The text does not name such content. This is an
interpretation, recorded in ADR 0433.

#### Scenario: Greys 235 and 255

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.8
  changes between code value 235, which is 159.11 cd/m2, and code value 255 on every frame at 10
  frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails, and each failure names the display
  with a gamma of 2.8

#### Scenario: Greys 236 and 255

- **WHEN** the same frames change between code value 236, which is 161.02 cd/m2, and 255
- **THEN** no change is a transition on either display and the rule set passes

### Requirement: Content that states a display gamma is also measured on a television

For content that states a display gamma of 2.2 or 2.8, the rule set SHALL measure the frames on the
display the content states and again on the BT.1886 display, with white at 200 cd/m2 and black at 0,
and SHALL fail when either measurement fails. It SHALL list the interpretation
`stated-display-gamma-also-on-a-television`. This is an interpretation, recorded in ADR 0433.

#### Scenario: Greys 232 and 255 with a stated gamma of 2.2

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 232 and code value 255 on every frame at 10 frames a second for
  3 seconds
- **THEN** the grey 232 is 162.45 cd/m2 at the 2.2 power and 159.41 cd/m2 on the BT.1886
  display, so each change is a transition on the television alone
- **AND** the rule set fails, and each failure names the BT.1886 display

#### Scenario: Greys 233 and 255 with a stated gamma of 2.2

- **WHEN** the same frames change between code value 233 and 255
- **THEN** no change is a transition on either display and the rule set passes

#### Scenario: A flash the stated display alone counts

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 94, which is 22.26 cd/m2 at the 2.2 power and
  18.23 cd/m2 on the BT.1886 display, on every frame at 10 frames a second for 3 seconds
- **THEN** the rule set fails, and each failure names the display with a gamma of 2.2
