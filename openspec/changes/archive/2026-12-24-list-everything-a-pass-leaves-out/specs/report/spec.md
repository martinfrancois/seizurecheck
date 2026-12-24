## ADDED Requirements

### Requirement: The report lists everything in the file that a pass does not cover

The JSON report SHALL list everything in the file that a pass says nothing about in `not_covered`, each entry once,
with an `id` for programs and a `text` for people. An `id` SHALL keep its meaning in every later release. The schema
SHALL say that a person should look at a pass with an `id` the reader does not know, and SHALL NOT close the list
of ids. The page of what a pass does not cover SHALL explain each `id`. Refer to ADR 0630.

#### Scenario: An ordinary file

- **WHEN** the command writes the report of a progressive video that was analysed whole and states its length
- **THEN** the list has the entry `moving-flashes` alone

#### Scenario: A part of the video that was not analysed

- **WHEN** the report gives a start left out, dropped pictures, empty frame slots or an unstated length
- **THEN** the list has the entry `start-left-out`, `dropped-pictures`, `empty-frame-slots` or `unstated-length`

#### Scenario: A last picture that is cut short

- **WHEN** the decoder leaves out the last picture of an MPEG video because the file holds only part of it
- **THEN** the list has the entry `last-picture-left-out`

#### Scenario: A file with two video streams

- **WHEN** the command checks one of them
- **THEN** the list has the entry `other-video-streams`

#### Scenario: A time range

- **WHEN** the verdicts cover a time range that is not the whole file
- **THEN** the list has the entry `outside-the-time-range`

#### Scenario: A list that contradicts the video

- **WHEN** a report is given a start left out and no entry for it, or the entry and no start left out
- **THEN** the report is refused

#### Scenario: Interlaced frames without a word on their fields

- **WHEN** a report of interlaced frames holds no field measurement and no entry `flashes-between-fields`
- **THEN** the report is refused

#### Scenario: The pipeline example meets an id it does not know

- **WHEN** the example of the page for automatic pipelines reads a pass with an `id` its service has not accepted
- **THEN** its outcome is `pass that needs attention`, with the `id` and the text as the reason

## MODIFIED Requirements

### Requirement: The report names what seizurecheck does not check

The report SHALL list what seizurecheck does not check yet in the video among what a pass does not
cover, and the HTML report SHALL say so next to the verdicts. Every report SHALL name some flashes on an object that moves across the
picture. A report whose fields were not measured to the end, of a video with a frame that holds two
interlaced fields or whose stream says it does, SHALL also name flashes between the two fields.
Refer to ADR 0159 and ADR 0465.

#### Scenario: Patterns not checked

- **WHEN** a report is given regular patterns as not checked
- **THEN** it lists them as not covered by any verdict, and the HTML report says that a pass says
  nothing about them

#### Scenario: A progressive video

- **WHEN** the command writes a report of a video whose frames are all progressive
- **THEN** its list of what seizurecheck does not check yet is `moving-flashes`

#### Scenario: An interlaced video

- **WHEN** the command writes a report of a video whose first frame holds two fields, and the field
  model does not admit it
- **THEN** its list is `moving-flashes` and `flashes-between-fields`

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

### Requirement: The report says why the fields were not measured

For an interlaced file whose fields were not measured, the summary SHALL say "The fields were
not measured" and why, the text of the entry `flashes-between-fields` in the JSON report SHALL end
with the same words, and the HTML report SHALL show them. A report whose fields were measured to the
end, and the report of a progressive file, SHALL NOT have that entry.

#### Scenario: A file the field model refuses at its first picture

- **GIVEN** an interlaced MOV file whose sample table gives its pictures two durations
- **WHEN** the command writes its reports
- **THEN** the text of `flashes-between-fields` says that the field model cannot prove the exact time of each picture
  and names the two durations
- **AND** the summary and the HTML report say the same

#### Scenario: A progressive file

- **GIVEN** a progressive file
- **WHEN** the command writes its report
- **THEN** the report has no entry `flashes-between-fields`

### Requirement: A conflict between the stored and measured field orders is visible

When the command measures fields and the container of the selected stream
states the opposite display order, the summary and HTML report SHALL name
the player's unmeasured order and the measured order. The JSON report SHALL
give the same limitation as the entry `other-field-order` of
`not_covered`. The measurement SHALL retain
the decoder's order.

#### Scenario: A MOV file asks for the bottom field first

- **GIVEN** a ProRes track whose pictures decode top field first and whose
  field order atom states bottom field first on display
- **WHEN** the command measures the fields
- **THEN** the reports name flashes shown bottom field first as unchecked
- **AND** the report identifies top field first as the order measured

#### Scenario: A MOV file asks for the top field first

- **GIVEN** a ProRes track whose pictures decode bottom field first and whose
  field order atom states top field first on display
- **WHEN** the command measures the fields
- **THEN** the reports name flashes shown top field first as unchecked
- **AND** the report identifies bottom field first as the order measured

#### Scenario: An MXF file states the other field dominance

- **GIVEN** an MPEG-2 track in MXF whose pictures decode top field first and whose descriptor
  gives a video line map and a field dominance that show the bottom field first
- **WHEN** the command measures the fields
- **THEN** the reports name flashes shown bottom field first as unchecked

#### Scenario: The order agrees or the container states no order

- **WHEN** the measured field order agrees with the container or the container
  gives no interlaced display order
- **THEN** the reports give no field order warning
