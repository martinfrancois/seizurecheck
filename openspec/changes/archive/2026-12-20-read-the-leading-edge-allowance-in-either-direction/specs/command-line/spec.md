## MODIFIED Requirements

### Requirement: The summary leaves the details to the reports

The summary SHALL leave to the reports the full name, edition and analysis version of each rule
set, the clause of each finding, what a flash is, the list and the count of interpretations, what
their lenient readings do, the readings not evaluated, the evidence notes and the photometric
model of each verdict. Why:
`docs/adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md`.

#### Scenario: What the summary leaves to the reports

- **WHEN** a video fails Ofcom only because its rises alone are 360 ms or more apart, at 30
  frames per second
- **THEN** the HTML report says the failure rests on one interpretation alone, and the summary
  does not
