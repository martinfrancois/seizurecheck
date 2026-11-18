## MODIFIED Requirements

### Requirement: The Trace Center test videos get their listed verdict

Every Trace video SHALL be compared with its unchanged listed overall and kind verdicts under
every applicable rule set. Tests SHALL enumerate disagreements exactly, with reasons, rejecting
unlisted or stale entries. Release acceptance SHALL require the case resolution and regression
evidence of ADR 0256. Uncertain interpretations SHALL remain open until resolved by evidence or
correction. Incomplete analysis SHALL NOT count as a complete pass.

#### Scenario: Agreement per rule set

- **WHEN** the 334 videos of the seventeen sets are analysed
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 each agree with 131 of 138 lists, WCAG 2.3.1
  with 48 of 52 and the Trace Center 2024 proposal with 166 of 176
- **AND** accepting a source conflict does not increase those literal agreement counts

#### Scenario: Demonstrable source conflict

- **WHEN** the original source pixels or events contradict a listed result under the applicable rule
- **THEN** a reviewed case decision with reproducible evidence and regression protection can accept
  that difference for the reference gate without replacing the original expectation
- **AND** the decision retains the original answer, actual outcome, pinned source identity, applicable
  rule and reproducible source calculation or frame/event evidence
- **AND** the actual difference remains in the exact disagreement ledger

#### Scenario: A change over two frames that a list expects to pass

- **WHEN** a video at 30 frames per second whose list expects a pass repeats a rise or a fall
  over two frames, each step just under the critical difference and the two together over it
- **THEN** the rule sets that count more than their limit of such changes fail it, and the test
  lists the expectation as not met, with the applied qualifying-duration interpretation as its reason
- **AND** the disagreement remains unresolved for release until the required case decision resolves
  the competing readings for that rule set with source-backed distinguishing regression evidence
- **AND** listing an exception, issue or applied interpretation alone does not resolve it

#### Scenario: The kind of flash

- **WHEN** a video of a set whose list names the kind of flash is analysed
- **THEN** the failures are compared with the listed kinds, with eight explicitly listed combined-set
  videos also failing for red where their lists pass them for red because of a two-frame change
- **AND** the four of those videos whose overall failures agree still need resolution of the kind
  disagreement for release acceptance

#### Scenario: An expectation that starts to agree

- **WHEN** an overall or kind verdict listed as not met agrees with its list
- **THEN** the test fails until the stale entry is removed
- **AND** the case evidence is reviewed before the disagreement ledger is updated

#### Scenario: Analysis does not complete

- **WHEN** an applicable reference analysis cannot finish
- **THEN** it is not counted as a complete pass or resolved by labelling it a source conflict
