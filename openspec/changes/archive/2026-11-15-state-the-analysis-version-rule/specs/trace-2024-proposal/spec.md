## MODIFIED Requirements

### Requirement: The rule set is labelled as a proposal

The rule set SHALL name itself "Trace Center 2024 proposal" and SHALL say in its edition that it is
the proposal of 17 December 2024 and not a standard. Its analysis version SHALL go up with every
change that could alter a verdict against the proposal, as ADR 0032 records, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number. Version 1 checked SDR content
only. Version 2 kept a pixel's last direction of change without a time limit.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against the Trace Center 2024 proposal
- **THEN** the result names the proposal, the analysis version that
  `crates/seizurecheck-core/tests/rule_set.rs` pins, and says that it is not a standard
