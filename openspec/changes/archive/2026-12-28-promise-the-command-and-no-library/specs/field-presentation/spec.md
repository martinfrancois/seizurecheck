## MODIFIED Requirements

### Requirement: Explicit same-field presentation

seizurecheck SHALL provide one `spatial-bob-repeat` presentation adapter, as the
interpretation recorded in ADR0264. Stored pictures SHALL stay the default.
The adapter SHALL preserve full width, full height, colour values and sample aspect ratio.
It SHALL retain every selected field row and fill missing rows by repeating the preceding
row of that field, using the following row only at the top boundary. It MUST NOT blend fields or claim to recover an unknown display.

#### Scenario: A top-first field-rate flash

- **GIVEN** 25 top-first pictures at 25 pictures per second, each with a white top field and
  black bottom field in a 40% patch, and exact source durations
- **WHEN** the caller selects spatial-bob-repeat
- **THEN** the adapter emits 50 full-height progressive samples at exact 1/50-second intervals
- **AND** luminance-flash analysis fails for that declared presentation

#### Scenario: Bottom-first order

- **GIVEN** the same samples declared bottom-first
- **WHEN** the caller selects spatial-bob-repeat
- **THEN** each source picture emits the black field before the white field

#### Scenario: Progressive pictures

- **GIVEN** progressive pictures with the required source metadata
- **WHEN** the caller selects spatial-bob-repeat
- **THEN** each picture is emitted once with unchanged pixels and timestamp
