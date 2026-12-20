## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `1.1`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

## ADDED Requirements

### Requirement: The report states the frame count and the format

The JSON report SHALL give in `video` the number of frames the analysis measured, the frame rate
on whose grid every frame sits or null, the scan as the decoded pictures state it, FFmpeg's names
for the codec and the container, and the index of the analysed stream. The HTML report SHALL give
the same facts in its "About this report" box. Why:
`docs/adr/0430-the-report-states-the-frame-count-frame-rate-scan-codec-and-container.md`.

#### Scenario: An interlaced MXF file

- **WHEN** a user checks a file of 25 MPEG-2 4:2:2 frames in MXF at 25 frames per second, top
  field first
- **THEN** `video` gives 25 frames, a frame rate of 25/1, the scan `top_field_first`, the codec
  `mpeg2video`, the container `mxf` and the stream 0
- **AND** the HTML report says "100 x 64 pixels, 25 frames, 0:01.00 long" and "mpeg2video in mxf,
  video stream 0; 25 frames per second, top field first"

### Requirement: The frame rate the report states

The frame rate in `video` SHALL be FFmpeg's `r_frame_rate` for the stream when every frame sits on
its grid, else the rate the file states when every frame sits on that grid, else null. A frame
lost from the grid SHALL keep the rate. A step over an MP4 edit boundary that is no whole number
of frame durations SHALL leave the frames with no rate. An animated image SHALL have no frame rate.

#### Scenario: Frames off every stated grid

- **WHEN** a user checks an H.264 file in Matroska whose frames are at 0, 40, 120, 160 and 400 ms
- **THEN** `video.frame_rate` is null and `video.frames` is 5

#### Scenario: Frames on every other slot of FFmpeg's rate

- **WHEN** a user checks an MPEG-1 elementary stream at 25 frames per second, for which FFmpeg
  gives an `r_frame_rate` of 50
- **THEN** `video.frame_rate` is 25/1

#### Scenario: A frame missing from a constant rate

- **WHEN** a user checks a file of 25 frames per second that lacks its frame at 200 ms
- **THEN** `video.frame_rate` is 25/1 and `video.empty_frame_slots.count` is 1
