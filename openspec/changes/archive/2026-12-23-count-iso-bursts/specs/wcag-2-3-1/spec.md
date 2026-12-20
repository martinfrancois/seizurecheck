## MODIFIED Requirements

### Requirement: More than three flashes within any one second break the limit

Under WCAG 2.2, in the definition of general flash and red flash thresholds, a pixel SHALL belong
to the flash area when it has more than three flashes, counted as more than six transitions,
within any one second. The text has no upper limit on the flash rate, so every transition counts.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

#### Scenario: Alternating frames at 240 frames per second

- **WHEN** the whole frame alternates between black and white at 240 frames per second
- **THEN** the rule set fails and ISO 9241-391 fails at onset
- **AND** the Trace Center 2024 proposal merges the flashes and passes

### Requirement: More than three red flashes within any one second break the limit

Under WCAG 2.2, in the definition of general flash and red flash thresholds, a pixel SHALL belong
to the red flash area when it has more than three red flashes, counted as more than six red
transitions, within any one second. Red transitions are counted apart from luminance
transitions. This is an interpretation, recorded in ADR 0048.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names the clause "general
  flash and red flash thresholds"

#### Scenario: Alternating frames at 144 frames per second

- **WHEN** the whole frame alternates between grey 127 and the red primary at 144 frames per
  second
- **THEN** the rule set fails and ISO 9241-391 fails at onset
- **AND** the Trace Center 2024 proposal merges the red flashes and passes
