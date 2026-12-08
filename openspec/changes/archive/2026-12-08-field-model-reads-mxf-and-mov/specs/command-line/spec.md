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

- **GIVEN** an MPEG-2 stream of field pictures, or MPEG-4 Part 2 in MOV with
  interlaced frames
- **WHEN** the command checks it
- **THEN** it measures the frames only and gives a verdict
- **AND** "Not checked" names flashes between the two fields of an interlaced frame
- **AND** "Note" says the fields were not measured and which condition the file does not meet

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

### Requirement: The summary names the measurement of each failure

For a file measured as frames and as fields, each failure the summary shows SHALL say after its
kind "in the frames" or "in the fields", and each warning SHALL end with "found in the frames" or
"found in the fields". The words of a file measured once SHALL not change, apart from the note
of an interlaced file that says why its fields were not measured.

#### Scenario: A field flash in the summary

- **WHEN** the command checks the generated field flash under WCAG 2.3.1
- **THEN** its row reads "luminance flashes in the fields" before the values

#### Scenario: The reason in the summary

- **WHEN** the command checks an interlaced MOV file of MPEG-4 Part 2 video
- **THEN** the summary says "The fields were not measured:" and the condition the file does not
  meet
