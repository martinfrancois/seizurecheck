## MODIFIED Requirements

### Requirement: An interlaced file is measured as frames and as fields

The command SHALL measure a file with a frame flagged interlaced twice when the field model of
ADR 0264 admits its first picture: as frames, both fields woven as decoded, and as the fields
of that model. A rule set SHALL fail when either measurement fails. A file the model refuses at
its first picture, or one whose fields would not fit in memory, SHALL be measured as frames
only. Refer to ADR 0364 (`docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md`).

#### Scenario: A flash between the two fields

- **GIVEN** 25 identical generated pictures at 25 a second whose top and bottom fields are white
  and black in a patch of 40% of the picture, top or bottom field first, in FFV1/AVI, MPEG-2
  in a transport stream or MXF, ProRes in MOV or H.264 in MP4
- **WHEN** the command checks it under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples and the rule set fails on a failure found in the fields

#### Scenario: A failure each measurement finds

- **GIVEN** a generated interlaced file whose woven frames show a stationary pattern and whose
  fields alternate in a patch
- **WHEN** the command checks it under ITU-R BT.1702-3
- **THEN** the rule set fails with a stationary pattern found in the frames and a luminance
  flash found in the fields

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

#### Scenario: Interlaced MXF and MOV

- **GIVEN** H.264 in MXF or in MOV with interlaced frames, each picture lasting one stated period
- **WHEN** the command checks it
- **THEN** it measures the frames and the fields

#### Scenario: A progressive file

- **WHEN** the command checks a file whose frames are all progressive
- **THEN** it measures the frames once and no failure names a measurement

#### Scenario: The model stops part way through the file

- **GIVEN** an MPEG-2 transport stream the model admits whose 20th picture has no timestamp
- **WHEN** the command checks it
- **THEN** the frames are measured to the end and the fields of the first 18 pictures
- **AND** a failure the fields found before that stays in the verdict
- **AND** "Note" says where the fields stopped and why, and "Not checked" names flashes between
  the two fields of an interlaced frame
