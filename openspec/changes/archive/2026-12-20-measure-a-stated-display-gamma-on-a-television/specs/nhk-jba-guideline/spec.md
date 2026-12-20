## ADDED Requirements

### Requirement: Content that states a display gamma of 2.8 is measured with a 2.8 power

Note 1 of the guideline sets the nominal peak of an SDR signal to 200 cd/m2, as ITU-R BT.1702 does.
For content that states a display gamma of 2.8, the rule set SHALL use the 2.8 power photometric
model with white at 200 cd/m2 and black at 0, and SHALL list the interpretation
`gamma-2-8-content-on-a-gamma-2-8-display`. The text does not name such content. This is an
interpretation, recorded in ADR 0433.

#### Scenario: Greys 235 and 255

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.8
  changes between code value 235, which is 159.11 cd/m2, and code value 255 on every frame at 10
  frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails, with failures that name the
  display with a gamma of 2.8

### Requirement: Content that states a display gamma is also measured on a television

For content that states a display gamma of 2.2 or 2.8, the rule set SHALL measure the frames on the
display the content states and again on the BT.1886 display, with white at 200 cd/m2 and black at 0,
and SHALL fail when either measurement fails. It SHALL list the interpretation
`stated-display-gamma-also-on-a-television`. This is an interpretation, recorded in ADR 0433.

#### Scenario: Greys 232 and 255 with a stated gamma of 2.2

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 232 and code value 255 on every frame at 10 frames a second for
  3 seconds
- **THEN** each change is a transition on both displays, and the rule set fails with failures
  that name the display with a gamma of 2.2 and failures that name the BT.1886 display

#### Scenario: A flash the stated display alone counts

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 94, which is 22.26 cd/m2 at the 2.2 power and
  18.23 cd/m2 on the BT.1886 display, on every frame at 10 frames a second for 3 seconds
- **THEN** the rule set fails, and each failure names the display with a gamma of 2.2
