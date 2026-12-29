## MODIFIED Requirements

### Requirement: Verdicts against ISO 9241-391 follow the 2016 text, and its analysis version starts at 1

The rule set SHALL name its standard as "ISO 9241-391:2016" and its edition as "first edition of
1 February 2016", and cite the clause numbers of that text. Its analysis version SHALL go up with
every change that could alter a verdict against this standard, as ADR 0032 and ADR 0329 record, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number. Version 1 is the first
release's, as ADR 0329 records. ADR 0351 records that the rule set follows the 2016 text.

#### Scenario: The name and the edition

- **WHEN** a video is analysed against ISO 9241-391
- **THEN** the summary names it "ISO 9241-391:2016" on its row, with the verdict
- **AND** both reports name "ISO 9241-391:2016" with the edition "first edition of 1 February
  2016"

#### Scenario: A pattern failure names the clause of the 2016 text

- **WHEN** a stationary pattern of 9 light stripes on black covers more than 40% of the frame for
  more than 0.5 s
- **THEN** the ISO 9241-391 failure names clause 5.3
