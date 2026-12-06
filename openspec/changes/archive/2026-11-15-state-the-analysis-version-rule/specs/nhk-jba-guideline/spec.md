## ADDED Requirements

### Requirement: The rule set states its edition, and its analysis version follows ADR 0032

The rule set SHALL name its standard as "NHK/JBA guideline" and its edition as "revision of 1 April
2020", and its verdicts are not provisional. Its analysis version SHALL go up with every change that
could alter a verdict against this guideline, as ADR 0032 records, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number. The scenarios below say what
versions 1 and 2 covered.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers flashes and scene changes only, and no regular pattern

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** a transition in the direction of the pixel's last one continued that run however long
  ago the last one was

#### Scenario: The current analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names the NHK/JBA guideline, revision of 1 April 2020, the analysis version
  that `crates/seizurecheck-core/tests/rule_set.rs` pins, not provisional

## REMOVED Requirements

### Requirement: The rule set states its edition and analysis version

**Reason**: It stated a number that every raise of the analysis version made wrong. The added
requirement states the rule and leaves the number to `crates/seizurecheck-core/tests/rule_set.rs`.

**Migration**: None; the code and the results do not change.
