## ADDED Requirements

### Requirement: H.264 picture parameter sets retain sequence descriptions

Each picture parameter set SHALL retain the readable sequence description resolved when parsed,
independently of later changes to that sequence number. A newly read picture set SHALL resolve
the current description. An unbound picture set SHALL NOT bind to a sequence that arrives later
unless the picture set is read again. ADR 0258 preserves the remaining validation and reset policy.

#### Scenario: An existing picture set retains four-bit frame numbers

- **WHEN** PPS 0 binds SPS 0 with four-bit frame numbers, then SPS 0 is replaced with an
  eight-bit description without repeating PPS 0
- **THEN** consecutive four-bit slice numbers 0, 1 and 2 are read without a gap
- **AND** a later slice numbered 4 reports a gap from 2 to 4

#### Scenario: A replacement picture set uses the new description

- **WHEN** PPS 0 is read again after that SPS replacement
- **THEN** eight-bit numbers 17, 18 and 19 are read without a gap
- **AND** a later slice numbered 21 reports a gap from 19 to 21

#### Scenario: Picture-set identifiers retain independent bindings

- **WHEN** PPS 0 retains four-bit SPS 0, PPS 1 binds six-bit SPS 1, and PPS 2 binds the
  replacement eight-bit SPS 0
- **THEN** each slice is read with its named PPS's retained description

#### Scenario: A different sequence identifier still resets the count

- **WHEN** a PPS switches between two SPS identifiers whose readable descriptions are equal
- **THEN** the existing conservative count reset still occurs
- **AND** a subsequent gap within the new count is still reported

#### Scenario: An initially unreadable sequence does not bind later

- **WHEN** a PPS is read without its sequence description and that sequence arrives later
- **THEN** slices naming that unbound PPS are passed over by the frame-number check
- **AND** reading the PPS again binds the now-readable sequence for subsequent gap checks

#### Scenario: An unreadable SPS replacement leaves an existing binding intact

- **WHEN** an existing PPS has a readable sequence and that SPS number is replaced by a
  description the reader cannot use
- **THEN** the existing PPS retains its readable description and still detects a subsequent gap

