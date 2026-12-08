## ADDED Requirements

### Requirement: An interlaced file is measured as frames and as fields

The command SHALL measure a file with a frame flagged interlaced twice when the field model of
ADR 0264 admits its first picture: as frames, both fields woven as decoded, and as the fields
of that model. A rule set SHALL fail when either measurement fails. A file the model refuses at
its first picture, or one whose fields would not fit in memory, SHALL be measured as frames
only. Refer to ADR 0364 (`docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md`).

#### Scenario: A flash between the two fields

- **GIVEN** 25 identical generated pictures at 25 a second whose top and bottom fields are white
  and black in a patch of 40% of the picture, top or bottom field first, in FFV1/AVI or MPEG-2
  in a transport stream
- **WHEN** the command checks it under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples and the rule set fails on a failure found in the fields

#### Scenario: A failure each measurement finds

- **GIVEN** a generated interlaced file whose woven frames show a stationary pattern and whose
  fields alternate in a patch
- **WHEN** the command checks it under ITU-R BT.1702-3
- **THEN** the rule set fails with a stationary pattern found in the frames and a luminance
  flash found in the fields

#### Scenario: A file outside the model's domain

- **GIVEN** an MPEG-2 stream of field pictures, or H.264 in MXF with interlaced frames
- **WHEN** the command checks it
- **THEN** it measures the frames only and gives a verdict
- **AND** "Not checked" names flashes between the two fields of an interlaced frame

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
"found in the fields". The words of a file measured once SHALL not change.

#### Scenario: A field flash in the summary

- **WHEN** the command checks the generated field flash under WCAG 2.3.1
- **THEN** its row reads "luminance flashes in the fields" before the values

## MODIFIED Requirements

### Requirement: A time range the file does not have gets no verdict

The command SHALL exit with code 2, print nothing to standard output, write no report and say
why on standard error when a TIME can't be read, when the range ends where it starts or before,
when it starts at or after the end of the file, when it ends after the end of the file, or when
no frame starts in it.

#### Scenario: An empty or reversed range

- **WHEN** a user checks a video with `--from 3 --to 0:03.0` or with `--from 3 --to 2.9`
- **THEN** the exit code is 2
- **AND** standard error says that the time range ends where it starts, or before it starts

#### Scenario: A range past the end of the file

- **WHEN** a user checks a video with `--to` one second after its end
- **THEN** the exit code is 2
- **AND** standard error says where the time range ends and where the file ends

#### Scenario: A range in which no frame starts

- **WHEN** a user checks a video at 20 frames per second with `--from 1.01 --to 1.04`
- **THEN** the exit code is 2
- **AND** standard error says that no frame of the video starts inside the time range

#### Scenario: A range in which a field starts and no frame does

- **WHEN** a user checks a top-field-first video at 25 frames per second, which the field model
  admits, with `--from 0.14 --to 0.15`
- **THEN** the exit code is 2, though the bottom field of the frame from 0.12 s starts at 0.14 s

#### Scenario: A range after the field model stopped

- **GIVEN** an interlaced file whose field model stopped at 0.72 s
- **WHEN** a user checks it with `--from 0.80 --to 0.96`
- **THEN** the frames of the range give the verdict
- **AND** "Note" says that the fields were not measured, because the model stopped before the
  time range

#### Scenario: A time that can't be read

- **WHEN** a user checks a video with `--from 1:5`
- **THEN** the exit code is 2
- **AND** standard error says that `1:5` is not a time

### Requirement: No analysis without the memory it needs

Before the analysis starts, the command SHALL estimate the memory the analysis will hold from the
picture size, the selected rule sets and the stated frame rate. When the frames' estimate exceeds
the memory the analysis may take, the run SHALL end with exit code 2 before the analysis starts
and say on standard error the picture size, the memory needed, the memory there is and what the
user can do. Why:
`docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory-mb` allows and `--standard`, and says there is no
  verdict

#### Scenario: An analysis that needs exactly the memory allowed

- **WHEN** the estimate equals the memory the analysis may take
- **THEN** the analysis starts

#### Scenario: An analysis that needs one byte more than allowed

- **WHEN** the estimate is one byte more than the memory the analysis may take
- **THEN** the run ends with exit code 2 before the analysis starts

#### Scenario: A small video within the memory allowed

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a video of 640 by 360 pixels at 20 frames
  per second whose centre flashes and fails
- **THEN** the exit code is 1
- **AND** standard error holds no memory warning

#### Scenario: The fields of an interlaced file do not fit

- **GIVEN** an interlaced file the field model admits, whose fields come more than 60 times a
  second
- **WHEN** the frames fit in the memory the analysis may take and the fields at twice the frame
  rate do not
- **THEN** the frames give the verdict, "Note" says that the fields were not measured and why,
  and "Not checked" names flashes between the two fields of an interlaced frame

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give, each as a value after its label, what about the file
the verdicts do not cover, such as other video streams, under "Note", the viewing condition where a
verdict depends on it under "Screen", and what seizurecheck does not check yet under "Not
checked". The summary SHALL leave the interpretations and their count to the reports.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked
- **THEN** the value labelled "Not checked" starts with "flashes on an object that moves across
  the picture; a pass says nothing about them"

#### Scenario: An interlaced file

- **WHEN** a video whose frames hold two interlaced fields is checked and the field model does
  not measure its fields to the end
- **THEN** the same value also names flashes between the two fields of an interlaced frame

#### Scenario: An interlaced file measured as fields to the end

- **WHEN** a video whose frames hold two interlaced fields is checked and the field model
  measures its fields to the end
- **THEN** the same value does not name flashes between the two fields of an interlaced frame
- **AND** "Note" says that the file was measured as frames and as fields and that the fields
  assume how a player shows them

#### Scenario: The interpretations

- **WHEN** a grey video that never changes is checked under every rule set
- **THEN** the summary neither lists nor counts the interpretations, and the reports list each,
  the JSON report with its lenient reading

#### Scenario: The evidence notes

- **WHEN** a video fails ITU-R BT.1702-3 on luminance flashes alone
- **THEN** the HTML and JSON reports hold its evidence notes, such as the one on the red
  distance, and the summary does not

#### Scenario: A frame missing from the grid

- **WHEN** an H.264 video at 25 frames per second lacks the frame at 0.2 s
- **THEN** a value labelled "Note" gives the note about the empty slot

### Requirement: Clipping and replay use prepared samples

Time-range selection SHALL follow field preparation. Still replay SHALL use the same
presentation and verify source identity and exact time. The frames and the fields SHALL each
be clipped to the same time range, and the stills of each measurement SHALL replay that
measurement.

#### Scenario: Clipping begins on the second field

- **GIVEN** a time range beginning at sample 7 in a top-first sequence
- **WHEN** analysis selects the range and writes a failure still
- **THEN** both select source picture 3, bottom field, at the same exact timestamp

## REMOVED Requirements

### Requirement: Explicit presentation selection

**Reason**: An option with one value hid the field measurement from everyone who did not know
to ask for it, and the default missed a field-rate strobe
([issue 439](https://github.com/martinfrancois/seizurecheck/issues/439)).

**Migration**: Drop `--presentation spatial-bob-repeat`. An interlaced file the model admits is
measured as fields without it, and as frames as well.
