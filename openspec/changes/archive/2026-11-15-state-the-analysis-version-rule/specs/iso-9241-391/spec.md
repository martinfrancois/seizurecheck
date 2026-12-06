## MODIFIED Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional

The rule set SHALL name its standard as "ISO 9241-391", state that its limits come from the 2014
draft, and mark every verdict as provisional. Its analysis version SHALL go up with every change
that could alter a verdict against this standard, as ADR 0032 records, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number.

#### Scenario: The provisional flag

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** only the result of ISO 9241-391 is provisional

#### Scenario: The earlier analysis versions

- **WHEN** a result names analysis version 1, 2, 3 or 4
- **THEN** version 1 covers luminance flashes only, version 2 luminance and red flashes on SDR
  content only, version 3 flashes only, and in version 4 a transition in the direction of the
  pixel's last one continued that run however long ago the last one was
