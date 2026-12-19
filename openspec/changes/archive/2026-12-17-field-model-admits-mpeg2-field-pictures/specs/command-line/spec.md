## MODIFIED Requirements

### Requirement: Interlaced files the field model admits are measured as frames and as fields

When an interlaced file meets the field model's conditions, the command SHALL measure its stored
frames and its presented fields without requiring a presentation option, taking field order from
the first coded field picture for MPEG-2 field-picture streams.

#### Scenario: A file outside the model's domain

- **GIVEN** an elementary MPEG-2 stream of field pictures without container timing, or MPEG-4 Part 2
  in MOV with interlaced frames
- **WHEN** the command checks it
- **THEN** it measures the frames only and gives a verdict
- **AND** "Not checked" names flashes between the two fields of an interlaced frame
- **AND** "Note" says the fields were not measured and which condition the file does not meet

#### Scenario: MPEG-2 frames coded as two field pictures

- **GIVEN** an MPEG-2 stream whose frames are coded as pairs of field pictures in a transport
  stream, MXF or MOV, with a one-field flash in a 40% patch, top or bottom field first
- **WHEN** the command checks it with no option
- **THEN** it measures the frames and the fields, taking the field order from the parity of the
  first coded field picture
- **AND** the rule sets report matching field-rate flash failures as for the paired frame-coded
  MPEG-2 stream
