# field-presentation Specification

## Purpose
Define the opt-in same-field reconstruction, exact source timing and sample identities used
by analysis, reports and still replay.

## Requirements

### Requirement: Explicit same-field presentation

The library SHALL provide one `spatial-bob-repeat` presentation adapter, as the
interpretation recorded in ADR0264. Stored pictures SHALL stay the library's default.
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

### Requirement: Timing and source identity remain explicit

Every prepared sample SHALL name its source picture and field and retain an exact interval.
Every source picture SHALL carry actual per-picture field flags, repeated-field metadata,
original timing values and timing provenance. A guessed frame rate, an unexplained decoded
duration, or the last observed timestamp gap MUST NOT establish the last picture's duration.

#### Scenario: Missing final duration provenance

- **GIVEN** pictures with strictly increasing timestamps but no independently established duration
  of one picture
- **WHEN** the command measures the fields
- **THEN** the model refuses that picture
- **AND** when it is the first picture, the frames as decoded give the verdict alone
- **AND** when it comes later, the fields before it keep what they found and the report says
  where they stopped

#### Scenario: Unsupported source state

- **GIVEN** repeated fields, changed field order, mixed progressive/interlaced pictures, a timing
  gap or repair, uncertain crop parity, or chroma whose field assignment is not established
- **WHEN** explicit field presentation is requested
- **THEN** preparation reports the unsupported condition without treating it as damaged video

### Requirement: Both measurements use the declared presentation

Flash and pattern analysis SHALL consume the prepared sequence exactly once. Reports SHALL
name the model, its reconstruction assumption, timing provenance and separate source-picture
and presentation-sample counts. The model MUST NOT claim universal interlace coverage.

#### Scenario: A static comb has alternating fields under repeat bob

- **GIVEN** identical stored pictures with alternating black and white rows
- **WHEN** repeat-bob presentation measures them
- **THEN** the measurements apply to alternating reconstructed fields
- **AND** the report identifies this as a declared reconstruction, not inferred source motion

### Requirement: Source mapping has bounded state

The fixed-order domain SHALL map presentation indices to source pictures and fields using
bounded state rather than retaining an entry per picture.

#### Scenario: A later source picture

- **GIVEN** a fixed top-first sequence with at least 200 emitted samples
- **WHEN** the caller asks for sample 199
- **THEN** the mapping names picture 99, bottom field, without a per-picture mapping table
