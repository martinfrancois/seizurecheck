## MODIFIED Requirements

### Requirement: One rule set covers WCAG 2.0, 2.1 and 2.2

The rule set SHALL name its standard as "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1" and SHALL
say that it follows the text of WCAG 2.2 with the current definition of a red flash. Its verdicts
SHALL not be provisional. Its analysis version SHALL go up with every change that could alter a
verdict against this criterion, as ADR 0032 records, and `crates/seizurecheck-core/tests/rule_set.rs`
pins the current number. The single choice is recorded in ADR 0010.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against WCAG 2.3.1
- **THEN** the result names WCAG 2.0, 2.1 and 2.2, the analysis version that
  `crates/seizurecheck-core/tests/rule_set.rs` pins, and is not provisional

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers SDR content only

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** a transition in the direction of the pixel's last one continued that run however long
  ago the last one was
