# field-presentation Specification Delta

## ADDED Requirements

### Requirement: A picture that says it holds two fields is interlaced

Where the decoding library does not mark a frame of two fields, the picture SHALL decide: in Apple
Intermediate Codec, SpeedHQ, MagicYUV, and in Canopus video by the part `FIEL` of the tag `INFO`. The field
model SHALL admit Canopus HQ, HQA and HQX in AVI, MP4 and MOV under the timing rules of those containers, in
the stated order. For the others only the frames SHALL be measured. A report SHALL state no field order that
the file does not state (ADR 0626).

#### Scenario: A flash between the fields of Canopus HQ

- **GIVEN** 25 equal frames of Canopus HQ in AVI or MOV whose top rows are light and whose bottom rows are dark, and
  whose pictures state either field as the first
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples, the stated field first, and the rule set fails on a failure found in the fields

#### Scenario: Two fields without a stated order

- **GIVEN** an Apple Intermediate Codec, SpeedHQ or MagicYUV file whose pictures hold two fields and whose container
  states no field order
- **WHEN** the command checks the file
- **THEN** the scan is `interlaced` in the JSON report and "interlaced, field order not stated" in the summary
- **AND** "Not checked" names flashes between the two fields and says that the fields were not measured

#### Scenario: The container states the order

- **GIVEN** an Apple Intermediate Codec picture that holds two fields, in a MOV track that states the top field first
- **WHEN** the command checks the file
- **THEN** the scan is `top_field_first` and the fields are not measured

#### Scenario: Pictures that say they are whole

- **GIVEN** Apple Intermediate Codec or Canopus HQ video whose pictures say that they are whole
- **WHEN** it is decoded
- **THEN** its frames are progressive
