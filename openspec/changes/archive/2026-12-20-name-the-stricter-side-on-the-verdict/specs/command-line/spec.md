## MODIFIED Requirements

### Requirement: The summary leaves the details to the reports

The summary SHALL leave to the reports the full name, edition and analysis version of each rule
set, the clause of each finding, what a flash is, the interpretations, what their lenient readings
do, the evidence notes and the photometric model of each verdict, except that a fail whose every
failure rests on a stricter side SHALL name that reading on its first row. Refer to ADR 0362 and
ADR 0453.

#### Scenario: What the summary leaves to the reports

- **WHEN** a video fails Ofcom only because its rises alone are 360 ms or more apart, at 30
  frames per second
- **THEN** the HTML report says the failure rests on one interpretation alone, and the summary
  does not
- **AND** the summary's Ofcom row and the HTML report's verdict say "every failure rests on the
  stricter side seizurecheck takes where the text is silent: the allowance applies only when the
  rises and the falls are both far enough apart (ofcom-pacing-follows-from-the-count)"

#### Scenario: A failure that remains names no stricter side

- **WHEN** a failure remains under every lenient reading seizurecheck evaluates for it
- **THEN** neither the summary nor the HTML report says "every failure rests on"
