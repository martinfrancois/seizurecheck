## MODIFIED Requirements

### Requirement: The selected presentation is the measured sequence

When the field presentation measures a file, the analyzer SHALL receive the prepared
progressive samples once, for both flash and pattern measurements, in an analysis of its own
next to that of the stored pictures. The stored-picture results SHALL not change. From the first
release on, a change of verdict SHALL raise each affected rule set's analysis version under
ADR0032.

#### Scenario: A temporal field flash

- **GIVEN** the same generated interlaced source and a supported exact source cadence
- **WHEN** stored-picture analysis passes and the field presentation fails
- **THEN** the rule set fails and the report names the model and the measurement of the failure
- **AND** no rule threshold or reference verdict is changed to obtain that result

#### Scenario: A stationary pattern survives reconstruction

- **GIVEN** equal source fields holding a stationary pattern in the supported spatial band
- **WHEN** the field presentation is analyzed
- **THEN** the pattern failure is reported with the same source-identity contract as flash failures
