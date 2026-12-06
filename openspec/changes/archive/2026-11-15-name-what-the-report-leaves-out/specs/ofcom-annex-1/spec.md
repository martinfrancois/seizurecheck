# Spec Delta

## MODIFIED Requirements

### Requirement: The nine-frame allowance follows from the count

Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1 accepts
flashes whose leading edges are 9 frames or more apart. seizurecheck SHALL read this as 9 frames at
the 25 frames per second of the United Kingdom, 360 ms, and SHALL have no separate test for it:
such flashes never put seven transitions within one second. This is an interpretation, recorded
in ADR 0157, and every verdict under the rule set SHALL list it as `nine-frames-are-360-ms`.

#### Scenario: Nine frames at 25 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 25 frames per second, 360 ms
- **THEN** the rule set passes

#### Scenario: Eight frames at 25 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 25 frames per second, 320 ms
- **THEN** the rule set fails

#### Scenario: Nine frames at 30 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 30 frames per second, 300 ms
- **THEN** the rule set fails, and its verdict lists `nine-frames-are-360-ms`
