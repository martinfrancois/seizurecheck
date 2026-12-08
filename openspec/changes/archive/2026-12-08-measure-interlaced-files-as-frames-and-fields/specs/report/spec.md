## ADDED Requirements

### Requirement: Each failure names the measurement that found it

In a report of a file measured as frames and as fields, every failure and every warning SHALL
name the measurement that found it, the frames or the fields: the JSON report as `found_in`, the
HTML report in a sentence under the failure. A report of a file measured once SHALL name none,
and its JSON report SHALL not hold `found_in`. A rule set SHALL fail when either measurement
fails.

#### Scenario: A failure in each measurement

- **GIVEN** a rule set whose frames fail on a stationary pattern and whose fields fail on a
  luminance flash
- **WHEN** the report is written
- **THEN** the rule set fails with both failures, the frames' first, each naming its measurement

#### Scenario: A failure without its measurement

- **WHEN** a report with a field measurement holds a failure that names no measurement
- **THEN** the report is refused as inconsistent

#### Scenario: Transition counts of both measurements

- **WHEN** the frames count 4 transitions over a span and the fields 7 over part of it
- **THEN** the report's count over that part is 7 and elsewhere 4

### Requirement: The report says where the fields stopped

Where the field model stopped before the end of a file after it measured fields of the checked
range, the report SHALL give the time and the reason, keep the failures the fields found before
that time and hold none after it. Where it stopped before the range, no field is measured and
the summary says why. Refer to
ADR 0364 (`docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md`).

#### Scenario: A picture without a timestamp part way through

- **GIVEN** a transport stream the model admits whose 20th picture has no timestamp
- **WHEN** the command writes its reports
- **THEN** the JSON report gives the stop at 18/25 s with the model's reason
- **AND** the HTML report says the fields were measured up to 0:00.72 only

#### Scenario: A field failure after the stop

- **WHEN** a report holds a field failure whose last sample is after the time the fields stopped
- **THEN** the report is refused as inconsistent

## MODIFIED Requirements

### Requirement: The report names what seizurecheck does not check

The report SHALL list what seizurecheck does not check yet in the video, and the HTML report SHALL say
so next to the verdicts. Every report SHALL name flashes on an object that moves across the picture. A report whose
fields were not measured to the end, of a video with a frame that holds two interlaced fields or
whose stream says it does, SHALL also name flashes between the two fields. Refer to ADR 0159
(`docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`).

#### Scenario: Patterns not checked

- **WHEN** a report is given regular patterns as not checked
- **THEN** it lists them as not covered by any verdict, and the HTML report says that a pass says
  nothing about them

#### Scenario: A progressive video

- **WHEN** the command writes a report of a video whose frames are all progressive
- **THEN** its list of what seizurecheck does not check yet is `flashes on an object that moves across the picture`

#### Scenario: An interlaced video

- **WHEN** the command writes a report of a video whose first frame holds two fields, and the field
  model does not admit it
- **THEN** its list is `flashes on an object that moves across the picture` and `flashes between the two fields of an
  interlaced frame`

#### Scenario: A progressive video with interlaced frames later

- **WHEN** the first frame of a video is progressive and the decoder counts later frames of
  another field order
- **THEN** its list also names flashes between the two fields of an interlaced frame

#### Scenario: A stream that says it is interlaced

- **WHEN** every frame of a video is flagged progressive and the stream's parameters say it is
  interlaced
- **THEN** its list also names flashes between the two fields of an interlaced frame

#### Scenario: An explicit supported field presentation

- **WHEN** the command measures the fields of an interlaced video to its end
- **THEN** it does not list field flashes as unchecked within that declared model
- **AND** the report names the reconstruction assumption and its unknown-player limitation

#### Scenario: Fields measured part of the way

- **WHEN** the field model stops before the end of an interlaced video
- **THEN** the list still names flashes between the two fields of an interlaced frame

### Requirement: A selected presentation names its source correspondence

A report with a field measurement SHALL name spatial-bob-repeat, its interpolation assumption,
source and analysis formats, source-picture and sample counts, and duration provenance.
Reported failure and still locations of the fields SHALL retain presentation index, source
picture and field. Default fields SHALL retain their meanings; from the first release on, optional additions SHALL raise the minor schema version. The model SHALL NOT imply universal interlace coverage.

#### Scenario: A failure begins in the second field

- **GIVEN** a failure beginning at presentation sample 7 in a TFF sequence
- **WHEN** the report and its still identify the source
- **THEN** both name source picture 3 and its bottom field
- **AND** the still has the exact sample time used by analysis
