## ADDED Requirements

### Requirement: The selected presentation is the measured sequence

When a caller selects explicit field presentation, the analyzer SHALL receive the prepared
progressive samples once, for both flash and pattern measurements. Default stored-picture
results SHALL remain unchanged. The new measurement SHALL raise each affected rule set's
analysis version under ADR0032, with the default reference-result fingerprints preserved.

#### Scenario: A temporal field flash

- **GIVEN** the same generated interlaced source and a supported exact source cadence
- **WHEN** stored-picture analysis passes and explicit field presentation fails
- **THEN** the report names the selected model and the rule set's new analysis version
- **AND** no rule threshold or reference verdict is changed to obtain that result

#### Scenario: A stationary pattern survives reconstruction

- **GIVEN** equal source fields holding a stationary pattern in the supported spatial band
- **WHEN** explicit field presentation is analyzed
- **THEN** the pattern failure is reported with the same source-identity contract as flash failures
