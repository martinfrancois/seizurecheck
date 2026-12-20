## ADDED Requirements

### Requirement: A conflict between the stored and measured field orders is visible

When the command measures fields and the container of the selected stream
states the opposite display order, the summary and HTML report SHALL name
the player's unmeasured order and the measured order. The JSON report SHALL
give the same limitation in `not_checked`. The measurement SHALL retain
the decoder's order.

#### Scenario: A MOV file asks for the bottom field first

- **GIVEN** a ProRes track whose pictures decode top field first and whose
  field order atom states bottom field first on display
- **WHEN** the command measures the fields
- **THEN** the reports name flashes shown bottom field first as unchecked
- **AND** the report identifies top field first as the order measured

#### Scenario: A MOV file asks for the top field first

- **GIVEN** a ProRes track whose pictures decode bottom field first and whose
  field order atom states top field first on display
- **WHEN** the command measures the fields
- **THEN** the reports name flashes shown top field first as unchecked
- **AND** the report identifies bottom field first as the order measured

#### Scenario: An MXF file states the other field dominance

- **GIVEN** an MPEG-2 track in MXF whose pictures decode top field first and whose descriptor
  gives a video line map and a field dominance that show the bottom field first
- **WHEN** the command measures the fields
- **THEN** the reports name flashes shown bottom field first as unchecked

#### Scenario: The order agrees or the container states no order

- **WHEN** the measured field order agrees with the container or the container
  gives no interlaced display order
- **THEN** the reports give no field order warning
