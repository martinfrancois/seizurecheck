## ADDED Requirements

### Requirement: Explicit presentation selection

The command SHALL accept `--presentation spatial-bob-repeat` to measure the declared
same-field reconstruction. Omitting the option SHALL retain stored-picture measurement.
An unsupported source SHALL produce exit code 2, no verdict and no fresh report. The
summary, JSON and HTML SHALL name the selected assumption without claiming it reproduces
an unknown player's display.

#### Scenario: Encoded fields contain a temporal flash

- **GIVEN** 25 identical generated FFV1/AVI pictures with opposite TFF or BFF fields in a 40% patch
- **WHEN** the command selects spatial-bob-repeat under WCAG
- **THEN** it measures 50 samples and returns a fail
- **AND** the default stored-picture invocation continues to pass

#### Scenario: The selected presentation is unsupported

- **GIVEN** a readable input without the required source timing or raster proof
- **WHEN** the command selects spatial-bob-repeat
- **THEN** it returns no verdict and writes no fresh JSON or HTML report

### Requirement: Clipping and replay use prepared samples

Time-range selection SHALL follow field preparation. Still replay SHALL use the same
presentation and verify source identity and exact time.

#### Scenario: Clipping begins on the second field

- **GIVEN** a time range beginning at sample 7 in a top-first sequence
- **WHEN** analysis selects the range and writes a failure still
- **THEN** both select source picture 3, bottom field, at the same exact timestamp
