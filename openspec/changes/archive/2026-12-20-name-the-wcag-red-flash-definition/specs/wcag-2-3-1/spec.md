## MODIFIED Requirements

### Requirement: One rule set covers WCAG 2.0, 2.1 and 2.2

The rule set SHALL name its standard as "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1" and its
edition as "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula". Its analysis
version SHALL go up with every change that could alter a verdict against this criterion, as ADR 0032
and ADR 0329 record, and `crates/seizurecheck-core/tests/rule_set.rs` pins the current number. The
single choice is recorded in ADR 0010.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against WCAG 2.3.1
- **THEN** the result names WCAG 2.0, 2.1 and 2.2, the analysis version that
  `crates/seizurecheck-core/tests/rule_set.rs` pins

#### Scenario: The edition names the red flash definition

- **WHEN** `seizurecheck --help` lists the rule sets, or a report names the WCAG rule set
- **THEN** its edition reads "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red
  formula"
