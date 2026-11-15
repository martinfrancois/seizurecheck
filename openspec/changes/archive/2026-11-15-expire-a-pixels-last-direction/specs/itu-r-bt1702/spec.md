# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "ITU-R BT.1702-3" and its edition as "11/2023", and its
verdicts are not provisional. Its analysis version SHALL be 5 and SHALL go up with every change
that could alter a verdict against this standard, as ADR 0032 records. Version 1 checked
luminance flashes only. Version 2 checked luminance and red flashes on SDR content only. Version
3 checked flashes only. Version 4 kept a pixel's last direction of change without a time limit.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers luminance flashes only

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** it covers SDR content only

#### Scenario: The third analysis version

- **WHEN** a result names analysis version 3
- **THEN** it covers flashes only, and no regular pattern

#### Scenario: The fourth analysis version

- **WHEN** a result names analysis version 4
- **THEN** a transition in the direction of the pixel's last one continued that run however long
  ago the last one was

#### Scenario: The fifth analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names ITU-R BT.1702-3, edition 11/2023, analysis version 5, not provisional
