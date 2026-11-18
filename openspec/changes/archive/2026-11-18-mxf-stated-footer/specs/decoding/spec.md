## ADDED Requirements

### Requirement: The footer stated by an MXF header

The decoder MUST refuse an MXF file as damaged when its header partition gives a nonzero
footer location and that location does not hold a complete footer partition pack inside the
file. Partition offsets MUST be relative to the first header partition, after any run-in.
When the header gives a zero footer location, the decoder MUST report unstated length.
Why: `docs/adr/0242-mxf-stated-footers-must-fit-the-file.md`.

#### Scenario: A cut in fill before the footer

- **WHEN** a complete MXF of 48 frames is cut in padding after its ninth essence item
- **THEN** decoding ends with a damage error instead of a verdict on the surviving prefix

#### Scenario: A complete file with a stated footer

- **WHEN** the complete MXF is decoded
- **THEN** all 48 frames are yielded without an unstated-length note

#### Scenario: A run-in before the header

- **WHEN** bytes precede the first header partition of a complete MXF
- **THEN** the decoder adds that run-in length to the footer offset

#### Scenario: No stated footer

- **WHEN** the header partition gives a zero footer location
- **THEN** the decoder reports unstated length instead of assuming a verified end
