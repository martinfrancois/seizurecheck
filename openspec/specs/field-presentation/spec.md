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

### Requirement: The field model checks H.264 picture times in an MPEG transport stream

For interlaced H.264 frame pictures in an MPEG transport stream, the field model SHALL
use the presentation time in each picture's packetised elementary stream header and
the interval of two clock ticks from its active sequence parameter set. Each picture
SHALL have its own stated time. In display order those times SHALL be one whole
picture interval apart. Refer to ADR 0425.

#### Scenario: A strobe in an H.264 broadcast recording

- **GIVEN** 24 flashes a second sampled at 50 fields a second and woven into 25 H.264
  frames a second with matching times in an MPEG transport stream
- **WHEN** the command checks the file
- **THEN** ITU-R BT.1702-3 and Ofcom fail on a luminance flash found in the fields

#### Scenario: The stream sends pictures out of display order

- **GIVEN** interlaced H.264 frame pictures with B pictures and a time on each picture
- **WHEN** the field model measures the file
- **THEN** each picture contributes two samples in display order at half the stated interval

#### Scenario: The stream omits a picture time

- **GIVEN** an H.264 transport stream with a missing presentation time
- **WHEN** the command checks the file
- **THEN** the field measurement stops and reports the missing time
- **AND** the command measures the frames to the end and keeps any earlier field failure

#### Scenario: The parser fills a missing time from a picture timing message

- **GIVEN** ten pictures at 25 Hz with the sixth PES time missing and a picture timing
  message from which FFmpeg reconstructs that time
- **WHEN** the model prepares the file
- **THEN** it keeps the first ten fields and stops at the sixth picture
- **AND** the frame check reads all ten pictures

#### Scenario: The stated interval disagrees with the pictures

- **GIVEN** an H.264 transport stream whose consecutive picture times disagree with
  the interval in the active sequence parameter set
- **WHEN** the field model encounters the disagreement
- **THEN** the report explains that the fields lack exact timing
- **AND** the frames still contribute their verdict

#### Scenario: A later picture repeats a time the decoder still holds

- **GIVEN** an H.264 transport stream whose sixth packet states the time of a P picture
  that the decoder has not yet shown, after a flash shown before both
- **WHEN** the command checks ITU-R BT.1702-3 and Ofcom with 1 or 20 threads
- **THEN** the field measurement stops at the first picture with the repeated time in
  display order and names the repeated time
- **AND** both rule sets fail on the earlier flash in the fields
