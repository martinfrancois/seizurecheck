# Spec Delta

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

### Requirement: Transition count over time

Each rule set's entry SHALL give, per kind of flash, the stretches of time in which the count the
rule set compares with its limit was above zero, with that count. The count is the number of
transitions within the last second that the rule set's flash area reached. The entry SHALL also
give, per kind it counts, the count above which the rule set fails. The report SHALL refuse to be
written when an entry gives two such limits for one kind, or two stretches of one kind that
overlap.

#### Scenario: A stretch of flashing

- **WHEN** the count of luminance transitions is 4 from 1 s to 2 s and zero elsewhere
- **THEN** the entry lists one luminance stretch from 1 s to 2 s with the count 4

#### Scenario: The limit of a passing rule set

- **WHEN** ITU-R BT.1702-3 passes and counts luminance and red flashes
- **THEN** its entry gives the count limit 6 for luminance flashes and 6 for red flashes

#### Scenario: Two limits for one kind

- **WHEN** an entry gives two count limits for luminance flashes
- **THEN** no report is written and the error names the rule set

#### Scenario: Overlapping stretches

- **WHEN** an entry gives a luminance stretch from 1 s to 2.5 s and another from 2 s to 4 s
- **THEN** no report is written and the error names the rule set

## ADDED Requirements

### Requirement: One self-contained HTML file

The HTML report SHALL be one file that a browser shows without a network connection. It SHALL NOT
hold a script, a reference to another file or address that a browser would load, a video, an
audio element, a frame or an embedded object. Links that a reader follows by clicking are
allowed.

#### Scenario: A report is opened offline

- **WHEN** the HTML report is written
- **THEN** every image in it is a `data:` address
- **AND** it holds no `<script>`, `<link>`, `<video>`, `<audio>`, `<iframe>`, `<object>` or
  `<embed>` element, and no `url(` or `@import` in its styles

### Requirement: The report never animates

The HTML report SHALL NOT move or change by itself: no CSS animation or transition, no SVG
animation, no animated image and no automatic refresh. Still frames SHALL be single PNG images.
Refer to ADR 0027 (`docs/adr/0027-command-defaults-exit-codes-and-report.md`).

#### Scenario: A report with still frames

- **WHEN** the HTML report embeds still frames of failures
- **THEN** each is a PNG without an animation chunk
- **AND** the report holds no `@keyframes`, `animation`, `transition`, `<animate`, `<set` or
  `http-equiv="refresh"`

### Requirement: The first screen says what failed and why

The HTML report SHALL open with a summary that gives, before any detail, the number of rule sets
that pass and fail and, for each rule set in the order analysed, its verdict and, for a fail, its
first failure in numbers: what failed, the measurement against the limit, the share of the area
and the time span.

#### Scenario: Two rule sets fail and one passes

- **WHEN** a video fails ITU-R BT.1702-3 with 8 luminance transitions in one second over 25.2%
  of the frame, fails WCAG 2.2 Success Criterion 2.3.1, and passes the NHK/JBA guideline
- **THEN** the summary comes before the first rule set's details and says "2 fail, 1 passes"
- **AND** the ITU-R line says the video fails with 8 transitions in one second against a limit of
  more than 6, over 25.2% of the frame

### Requirement: Each rule set shows its evidence

For each rule set the HTML report SHALL show its name, analysis version and verdict; whether the
verdict is provisional or the rule set is a proposal; each failure with its clause, time span,
measurements against limits and area; a timeline of failures and warnings over the video; a
static chart of the transition count over time with the count limit; the interpretations relied
on, each linked to its decision record; and the warnings.

#### Scenario: A failure inside a WCAG window

- **WHEN** a WCAG failure covers 22,400 pixels of a 341 x 256 window at column 800 and row 400
- **THEN** the report shows 25.7% of that window, its size and position, and the clause

#### Scenario: A failure that rests on an interpretation alone

- **WHEN** a failure rests on an interpretation alone
- **THEN** the report says it would pass under the lenient interpretation and names the
  interpretation

#### Scenario: A provisional verdict

- **WHEN** a rule set's verdict is provisional
- **THEN** the report says so next to the verdict

### Requirement: Measurements never round to their limit

The HTML report SHALL show each limit as the rule set states it, and write a measured value with
as many decimals as it takes to read on the same side of that limit as the value itself.

#### Scenario: A measurement just above its limit

- **WHEN** a failure lasted 5.004 s against a limit of more than 5 s
- **THEN** the report shows 5.004 s, not 5 s

#### Scenario: A measurement that rounding would carry across its limit

- **WHEN** a failure lasted 0.334 s against a limit of more than 0.333 s
- **THEN** the report shows 0.334 s against 0.333 s, not 0.33 s

### Requirement: Still frames with the flash area outlined

The HTML report SHALL embed the still frames the caller passes for a failure, each with the
flash area outlined, next to that failure. It SHALL refuse a still frame for a failure that
does not exist, one whose pixel data does not match its size, and one whose outline reaches
outside it.

#### Scenario: A still for a failure

- **WHEN** the caller passes one still frame with an outline for the first ITU-R failure
- **THEN** that failure shows the frame as a PNG with a rectangle over the outlined area

#### Scenario: A still for a failure that doesn't exist

- **WHEN** the caller passes a still frame for the third failure of a rule set with two
- **THEN** no report is written and the error names the rule set and the failure

#### Scenario: An outline outside the still

- **WHEN** the caller passes a still frame 64 pixels wide with an outline from column 40 that is
  32 pixels wide
- **THEN** no report is written and the error names the rule set and the failure

### Requirement: Viewing-condition warning

When the viewing condition is the default, the HTML report SHALL say on its first screen which
display and viewing distance the verdicts assume and that stating the real screen and distance
gives verdicts for that viewing condition. When the user stated the viewing condition, the report SHALL show
it without the warning. Refer to ADR 0021
(`docs/adr/0021-viewing-condition-default-with-override.md`).

#### Scenario: Default viewing condition

- **WHEN** the user stated no viewing condition
- **THEN** the report warns that the verdicts assume a 1920 x 1080 CSS-pixel display and patterns
  seen from 3.2 picture heights

#### Scenario: Stated viewing condition

- **WHEN** the user stated a screen of 1,210 x 680 mm seen from 2,500 mm
- **THEN** the report shows those values and no viewing-condition warning

### Requirement: Why rule sets disagree

The HTML report SHALL explain in plain words that each rule set has its own limits and ways of
measuring area, so a video can pass one and fail another, and that seizurecheck gives no verdict
across rule sets.

#### Scenario: Rule sets disagree

- **WHEN** a report holds a fail and a pass
- **THEN** the report explains why rule sets can disagree

### Requirement: Readable in light and dark surroundings

The HTML report SHALL follow the reader's light or dark setting, and every text and graphic colour
SHALL have a contrast ratio of at least 7:1 against the background it is drawn on, in both themes.
The outline on a still frame is drawn on the video's pixels instead, and one of its two strokes
SHALL reach at least 4.58:1 against any pixel. Links SHALL be underlined. Refer to ADR 0028
(`docs/adr/0028-html-report-follows-the-owners-ui-standards.md`).

#### Scenario: Contrast in both themes

- **WHEN** any foreground colour of the palette is drawn on its background
- **THEN** the contrast ratio is 7:1 or more in the light theme and in the dark theme

#### Scenario: The outline on any frame

- **WHEN** the outline is drawn on a pixel of any colour
- **THEN** its white or its black stroke has a contrast ratio of 4.58:1 or more against it

### Requirement: Values from the file are escaped

The HTML report SHALL escape every value that comes from the input file or the caller, so that a
file name or a colour description can't add markup to the report.

#### Scenario: A file name with markup

- **WHEN** the input file is named `<script>alert(1)&".mp4`
- **THEN** the report shows the name as text and holds no `<script>` element

### Requirement: Same input, same HTML

Two HTML reports written from equal input SHALL be equal byte for byte. The HTML SHALL hold no
time of the run and no path, and SHALL NOT call any video safe.

#### Scenario: The same report twice

- **WHEN** the same report with the same still frames is written as HTML twice
- **THEN** the two files are equal byte for byte
- **AND** neither contains the word "safe" or "unsafe"

### Requirement: Versions in the HTML report

The HTML report SHALL show the tool version, the schema version, the analysis version of each rule
set, and the input file's name, size and fingerprint.

#### Scenario: Versions shown

- **WHEN** seizurecheck 0.1.0 writes an HTML report with ITU-R BT.1702-3 at analysis version 3
- **THEN** the report shows tool version 0.1.0, analysis version 3 and the fingerprint
