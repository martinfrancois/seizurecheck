# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "Ofcom Guidance Notes, Section 2, Annex 1" and its edition
as the issue of 18 July 2017, and its verdicts are not provisional. Its analysis version SHALL be
4 and SHALL go up with every change that could alter a verdict against this standard, as ADR 0032
records. Version 1 checked luminance flashes only. Version 2 checked luminance and red flashes on
SDR content only. Version 3 counted every transition of moving content.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers luminance flashes only

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** it covers SDR content only

#### Scenario: The third analysis version

- **WHEN** a result names analysis version 3
- **THEN** it counted the transitions of balanced motion

#### Scenario: The fourth analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names Ofcom Guidance Notes, Section 2, Annex 1, the issue of 18 July 2017,
  analysis version 4, not provisional
