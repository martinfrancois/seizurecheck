## ADDED Requirements

### Requirement: A selected presentation names its source correspondence

An explicit-presentation report SHALL name spatial-bob-repeat, its interpolation assumption,
source and analysis formats, source-picture and sample counts, and duration provenance.
Reported failure and still locations SHALL retain presentation index, source picture and
field. Default fields SHALL retain their meanings; optional additions SHALL raise the minor schema version. The model SHALL NOT imply universal interlace coverage.

#### Scenario: A failure begins in the second field

- **GIVEN** a failure beginning at presentation sample 7 in a TFF sequence
- **WHEN** the report and its still identify the source
- **THEN** both name source picture 3 and its bottom field
- **AND** the still has the exact sample time used by analysis

## MODIFIED Requirements

### Requirement: The report names what seizurecheck does not check

The report SHALL list what seizurecheck does not check yet in the video, and the HTML report SHALL say
so next to the verdicts. Every report SHALL name flashes on a moving object. A stored-picture report of a video
with a frame that holds two interlaced fields, or whose stream says it does, SHALL also name flashes
between the two fields of an interlaced frame. Refer to ADR 0159
(`docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`).

#### Scenario: Patterns not checked

- **WHEN** a report is given regular patterns as not checked
- **THEN** it lists them as not covered by any verdict, and the HTML report says that a pass says
  nothing about them

#### Scenario: A progressive video

- **WHEN** the command writes a report of a video whose frames are all progressive
- **THEN** its list of what seizurecheck does not check yet is `flashes on a moving object`

#### Scenario: An interlaced video

- **WHEN** the command writes a stored-picture report of a video whose first frame holds two fields
- **THEN** its list is `flashes on a moving object` and `flashes between the two fields of an
  interlaced frame`

#### Scenario: A progressive video with interlaced frames later

- **WHEN** stored-picture measurement is selected and the first frame of a video is progressive and the decoder counts later frames of
  another field order
- **THEN** its list also names flashes between the two fields of an interlaced frame

#### Scenario: A stream that says it is interlaced

- **WHEN** stored-picture measurement is selected and every frame of a video is flagged progressive and the stream's parameters say it is
  interlaced
- **THEN** its list also names flashes between the two fields of an interlaced frame


#### Scenario: An explicit supported field presentation

- **WHEN** the command successfully measures spatial-bob-repeat
- **THEN** it does not list field flashes as unchecked within that declared model
- **AND** the report names the reconstruction assumption and its unknown-player limitation
