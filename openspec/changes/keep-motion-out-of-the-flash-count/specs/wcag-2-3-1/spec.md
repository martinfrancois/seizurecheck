# Spec Delta

## MODIFIED Requirements

### Requirement: One rule set covers WCAG 2.0, 2.1 and 2.2

The rule set SHALL name its standard as "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1" and SHALL
say that it follows the text of WCAG 2.2 with the current definition of a red flash. Its verdicts
SHALL not be provisional. Its analysis version SHALL be 3 and SHALL go up with every change that
could alter a verdict against this criterion, as ADR 0032 records. Version 1 checked SDR content
only. Version 2 counted every transition of moving content. The single choice is recorded in ADR 0010.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against WCAG 2.3.1
- **THEN** the result names WCAG 2.0, 2.1 and 2.2, analysis version 3, and is not provisional
