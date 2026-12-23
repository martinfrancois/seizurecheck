# report

## MODIFIED Requirements

### Requirement: The limit a failure broke

Each failure SHALL name the limit it broke: the flash limit, the flashes, strength or duration of
a relaxed tier, the limit on scene changes, the limit of flashes that move across the picture, or the area
limit of a pattern rule. A failure of a
tier's strength SHALL give the strength limit, and one of its duration the times of the two
transitions the duration runs between.

#### Scenario: The duration of the relaxed tier

- **WHEN** flashing under the relaxed tier of the NHK/JBA guideline runs from a transition at
  0.5 s to one at 2.75 s
- **THEN** the failure names the tier's duration limit with those two times and a measured 2.25 s
  against a limit of more than 2 s

#### Scenario: A flash that moves

- **WHEN** a failure was found by the count over the whole frame alone
- **THEN** the JSON report names its limit `moving_flashes`, with the transitions in one second and the area

### Requirement: The limit and the warnings in words

The HTML report SHALL say, for a failure whose limit is not the flash limit, the limit on scene
changes or the area limit of a pattern, which limit it broke, in words such as "Limit: the
strength of the relaxed tier, a run of more than 40 cd/m2". It SHALL say of a failure whose
clause is a recommendation that the clause is one. It SHALL show each warning with its kind,
time span, area and clause, and draw the limit above which a relaxed tier applies as its own line
in the chart.

#### Scenario: A failure of the tier's duration

- **WHEN** a failure breaks the duration of the relaxed tier from a transition at 0:00.50 to one
  at 0:02.75
- **THEN** the report says "Limit: the duration of the relaxed tier, flashing from 0:00.50 to
  0:02.75" and "lasted 2.25 s (the limit is 2 s; more than 2 s fails)"

#### Scenario: A recommendation

- **WHEN** a stationary pattern fails ISO 9241-391:2016 5.3
- **THEN** the report says that the clause is a recommendation

#### Scenario: A flash on an object that moves

- **WHEN** a failure breaks the limit of flashes that move
- **THEN** the report says "Limit: flashes that move across the picture"

### Requirement: The report names what seizurecheck does not check

The report SHALL list what seizurecheck does not check yet in the video, and the HTML report SHALL say
so next to the verdicts. Every report SHALL name some flashes on an object that moves across the
picture. A report whose fields were not measured to the end, of a video with a frame that holds two
interlaced fields or whose stream says it does, SHALL also name flashes between the two fields.
Refer to ADR 0159 and ADR 0465.

#### Scenario: Patterns not checked

- **WHEN** a report is given regular patterns as not checked
- **THEN** it lists them as not covered by any verdict, and the HTML report says that a pass says
  nothing about them

#### Scenario: A progressive video

- **WHEN** the command writes a report of a video whose frames are all progressive
- **THEN** its list of what seizurecheck does not check yet is `some flashes on an object that moves across the picture`

#### Scenario: An interlaced video

- **WHEN** the command writes a report of a video whose first frame holds two fields, and the field
  model does not admit it
- **THEN** its list is `some flashes on an object that moves across the picture` and `flashes between the two fields of an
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

### Requirement: A possible flash on a moving object says what seizurecheck can't judge

The JSON report SHALL give the warning kind `moving_flash`. The HTML report SHALL say that an
object may flash while it moves or lights in different places may flash in turn, that seizurecheck
can't judge which, that the verdict does not change, and that a video without the warning can still
hold such a flash. The summary SHALL name the warning and its area. The case SHALL stay in the
list of what is not checked.

#### Scenario: A flash on a moving object in every report

- **WHEN** a video with a patch over 30% of the frame that flashes and jumps past its own width before each flash is checked
- **THEN** the exit code is 0, each rule set has a warning of kind `moving_flash`, the HTML report
  says "Possible flash on a moving object" with its time span, and the summary says "possible flash
  on a moving object" with the area
