## ADDED Requirements

### Requirement: Content that states a display gamma of 2.2 is measured with a 2.2 power

Note 1 of the guideline sets the nominal peak of an SDR signal to 200 cd/m2, as ITU-R BT.1702 does.
For content that states a display gamma of 2.2, the rule set SHALL use the 2.2 power photometric
model with white at 200 cd/m2 and black at 0, and SHALL list the interpretation
`gamma-2-2-content-on-a-gamma-2-2-display`. The text does not name such content. This is an
interpretation, recorded in ADR 0332.

#### Scenario: 8-bit code value 90

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 90, which is 20.23 cd/m2, on every frame
  at 10 frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails

#### Scenario: 8-bit code value 89

- **WHEN** the same frames change between code value 0 and code value 89, which is 19.74 cd/m2
- **THEN** no change is a transition and the rule set passes
