## ADDED Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional, and its analysis version starts at 1

The rule set SHALL name its standard as "ISO 9241-391", state that its limits come from the 2014
draft, and mark every verdict as provisional. Its analysis version SHALL go up with every change
that could alter a verdict against this standard, as ADR 0032 and ADR 0329 record, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number. Version 1 is the first release's, as ADR 0329 records.

#### Scenario: The provisional flag

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** only the result of ISO 9241-391 is provisional


## REMOVED Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional
