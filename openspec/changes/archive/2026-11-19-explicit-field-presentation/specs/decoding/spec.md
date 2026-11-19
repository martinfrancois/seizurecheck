## ADDED Requirements

### Requirement: Picture facts precede presentation

The decoder SHALL retain each picture's actual field flags, repeat count, original timing
values and resolved-clock provenance before stream-level metadata flattens them. Raw frame
iteration SHALL retain its existing behavior. An independently stated source interval SHALL
be distinguished from a positive decoder duration. Unproved facts SHALL remain unknown.

#### Scenario: Field order changes between decoded pictures

- **GIVEN** three TFF pictures followed by three BFF pictures
- **WHEN** the caller reads per-picture metadata
- **THEN** the six orders retain the change
- **AND** the raw frame iterator retains its existing fixed format and note

#### Scenario: AVI declares a picture interval

- **GIVEN** a selected AVI stream with positive raw scale/rate and corroborated chunk timing
- **WHEN** the decoder exposes source intervals
- **THEN** it converts the declaration exactly into resolved timestamp ticks
- **AND** the last picture retains that independent duration
- **AND** missing declarations or a nonintegral conversion remain unknown
