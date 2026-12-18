# Spec Delta

## ADDED Requirements

### Requirement: The WCAG verdict says its level and the criteria it does not check

The HTML report SHALL say under the WCAG rule set's verdict that Success Criterion 2.3.1 is
Level A and that 2.3.2 and 2.2.2 are not checked.

#### Scenario: A report holds the WCAG rule set

- **WHEN** the HTML report is written with the WCAG rule set
- **THEN** it says "Success Criterion 2.3.1, Level A. 2.3.2 and 2.2.2 are not checked."
