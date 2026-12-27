# field-presentation Specification Delta

## ADDED Requirements

### Requirement: The JSON report names where the field order comes from

When the field model measures a file, the JSON report SHALL give the origin of the field order: the decoder where it
flags the order, the header of the picture where the decoder flags none and the header states it, and the order of
coding otherwise. Refer to ADR 0626
(`docs/adr/0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md`).

#### Scenario: The decoder flags the order

- **GIVEN** interlaced MPEG-2 video, whose decoder flags each frame as bottom field first
- **WHEN** the command checks the file
- **THEN** the JSON report gives `decoder_output` as the origin of the field order

#### Scenario: The header of each picture states the order

- **GIVEN** Canopus HQ video whose pictures state which field is shown first
- **WHEN** the command checks the file
- **THEN** the JSON report gives `picture_header` as the origin of the field order
