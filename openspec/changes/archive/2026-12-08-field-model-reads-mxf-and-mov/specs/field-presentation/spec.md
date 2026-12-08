## ADDED Requirements

### Requirement: The model reads the clock of MXF, MP4 and MOV files

The field model SHALL admit MPEG-2, H.264, ProRes and DNxHD video in MXF, MP4 and MOV files
whose container states the time of every picture: one picture per edit unit in MXF, one duration
for every picture in the sample table of MP4 and MOV. The field order SHALL come from the
decoder's flag on each picture. Refer to ADR 0368
(`docs/adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md`).

#### Scenario: A strobe sampled at 1080i25 in MXF or MOV

- **GIVEN** 24 full-frame flashes a second sampled at 50 fields a second and woven into 25
  interlaced frames a second, in MXF or MOV
- **WHEN** the command measures the file
- **THEN** ITU-R BT.1702-3 and Ofcom fail on a luminance flash found in the fields

#### Scenario: A sample table with two durations

- **GIVEN** an interlaced MOV file whose sample table gives one picture twice the duration of
  the others
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because the field model cannot prove the exact time of each
  picture

#### Scenario: A fragmented MP4 file

- **GIVEN** an interlaced H.264 file written in fragments
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because the field model cannot prove the exact time of each
  picture where seizurecheck reads it

#### Scenario: A MOV file that states the opposite field order

- **GIVEN** a MOV file whose `fiel` atom says bottom field first and whose decoder flags every
  picture top field first
- **WHEN** the field model measures it
- **THEN** it shows the top field of each picture first


### Requirement: MPEG-2 in MXF and MOV passes the header checks of a transport stream

The field model SHALL admit an MPEG-2 picture in MXF or MOV only when the headers of every
picture sent to the decoder so far pass the checks of the transport stream path and state the
container's frame rate. Refer to ADR 0368.

#### Scenario: MPEG-2 field pictures in MXF or MOV

- **GIVEN** an MPEG-2 stream of frames coded as two field pictures, in MXF or in MOV
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because seizurecheck does not read the field timing of
  such a file, as in a transport stream

### Requirement: A refusal names its condition

When the field model refuses a picture, it SHALL name the condition the file does not meet,
one of: a format whose field timing seizurecheck reads, the exact time of each picture, a top
row that is the top row stored, and a stated field order, and say what in the file showed it.

#### Scenario: A codec whose fields the model does not read

- **GIVEN** interlaced MPEG-4 Part 2 video in a MOV file
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because seizurecheck does not read the field timing of
  this file, and names the formats it reads
