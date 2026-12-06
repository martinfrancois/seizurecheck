## ADDED Requirements

### Requirement: The rule set states its edition, and its analysis version starts at 1 and follows ADR 0032

The rule set SHALL name its standard as "ITU-R BT.1702-3" and its edition as "11/2023", and its
verdicts are not provisional. Its analysis version SHALL go up with every change that could alter a
verdict against this standard, as ADR 0032 and ADR 0329 record, and `crates/seizurecheck-core/tests/rule_set.rs`
pins the current number. Version 1 is the first release's, as ADR 0329 records.

#### Scenario: The current analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names ITU-R BT.1702-3, edition 11/2023, the analysis version that
  `crates/seizurecheck-core/tests/rule_set.rs` pins, not provisional

## REMOVED Requirements

### Requirement: The rule set states its edition, and its analysis version follows ADR 0032
