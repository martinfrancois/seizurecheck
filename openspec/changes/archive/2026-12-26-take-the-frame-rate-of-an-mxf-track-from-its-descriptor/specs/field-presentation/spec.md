# field-presentation Specification Delta

## ADDED Requirements

### Requirement: The frame rate of an MXF track

Where the decoding library gives no average frame rate for an MXF track, the field model SHALL take the sample rate
that every picture descriptor of a final header states, and compare it with the edit rate of the track. Without
either, it SHALL refuse the file. Refer to ADR 0628
(`docs/adr/0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md`).

#### Scenario: ProRes in MXF

- **GIVEN** 25 equal frames of ProRes in MXF whose fields flash between them, for which the library gives no average
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples, and the rule set fails on a failure found in the fields

#### Scenario: Descriptors that state two rates

- **GIVEN** an MXF file without an average frame rate whose picture descriptors state 25 and 50 pictures a second
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because the header gives no single, final frame rate

#### Scenario: A header that is not final

- **GIVEN** interlaced ProRes in an MXF file whose header partition is marked as open and states 25 pictures a second
- **WHEN** the command checks the file
- **THEN** "Not checked" says that the header gives no single, final frame rate

#### Scenario: Another rate than the edit rate

- **GIVEN** interlaced ProRes in an MXF file whose descriptor states 50 pictures a second and whose edit rate is 25
- **WHEN** the command checks the file
- **THEN** "Not checked" says that the track does not have one picture per edit unit

## MODIFIED Requirements

### Requirement: A picture that says it holds two fields is interlaced

Where the decoding library does not mark a frame of two fields, the picture SHALL decide: in Apple
Intermediate Codec, SpeedHQ, MagicYUV, and in Canopus video by the part `FIEL` of the tag `INFO`. The field
model SHALL admit Canopus HQ, HQA and HQX in AVI, MXF, MP4 and MOV under the timing rules of those containers, in
the stated order. For the others only the frames SHALL be measured. A report SHALL state no field order that
the file does not state (ADR 0626).

#### Scenario: A flash between the fields of Canopus HQ

- **GIVEN** 25 equal frames of Canopus HQ in AVI, MXF or MOV whose top rows are light and whose bottom rows are dark, and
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
