## MODIFIED Requirements

### Requirement: Exact distance between two chromaticities

The analysis core SHALL give the squared distance between two chromaticities as an exact fraction
of the integer tristimulus values: over the common denominator of the two colours' u' and v', the
sum of the squared differences of the numerators, compared in 256 bits. The u' and v' rounded to
1/65,536 SHALL serve for reading only. This is recorded in ADR 0210.

#### Scenario: Two colours less than 0.2 apart

- **WHEN** the distance between (139, 50, 50) and (60, 132, 132) is taken
- **THEN** it is 0.1955, not more than 0.2

#### Scenario: Two colours more than 0.2 apart

- **WHEN** the distance between (101, 34, 34) and (9, 63, 63) is taken
- **THEN** it is 0.2058, more than 0.2

#### Scenario: The brightest colours of PQ content

- **WHEN** the distance between red and blue of 16-bit PQ content at 10,000 cd/m2 is taken
- **THEN** it is compared without an overflow, and is more than 0.2
