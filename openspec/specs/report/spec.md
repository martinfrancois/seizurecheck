# report Specification

## Purpose
What the report of one analysis contains, for a person and for a script, and how its JSON form
stays a stable, versioned contract that other programs can rely on.

## Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `5.0`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

#### Scenario: H.264 sequence timing in a transport stream

- **WHEN** a report describes fields measured at the rate in the H.264 video usability
  information
- **THEN** the JSON interval origin is `h264_vui`
- **AND** the HTML report names the H.264 sequence timing

### Requirement: Schema changes are versioned

From the first release on, a change that removes or renames a field, changes its type or meaning,
or narrows the values it may hold SHALL raise the major number of `schema_version` and reset the
minor number, and a change that only adds a field or an enumeration value SHALL raise the minor
number. Before it, `schema_version` stays 1.0, as ADR 0329 records. Readers SHALL be able to
ignore fields and enumeration values they don't know.

#### Scenario: A field is added

- **WHEN** a release adds a field to the report
- **THEN** `schema_version` goes from `1.0` to `1.1`

#### Scenario: A field is renamed

- **WHEN** a release renames a field of the report
- **THEN** `schema_version` goes from `1.1` to `2.0`

### Requirement: A fail lists its failures and a pass lists none

A rule set's verdict SHALL be `fail` exactly when its entry lists at least one failure. The report
SHALL refuse to be written when a verdict contradicts the failures, and SHALL say which rule set
is wrong.

#### Scenario: A fail without a failure

- **WHEN** a rule set's verdict is `fail` and it lists no failure
- **THEN** no report is written and the error names the rule set

#### Scenario: A pass with a failure

- **WHEN** a rule set's verdict is `pass` and it lists a failure
- **THEN** no report is written and the error names the rule set

### Requirement: Each failure carries its evidence

Each failure SHALL give what failed (luminance flash, red flash, scene change, stationary pattern
or changing pattern), the clause it broke and whether that clause is a recommendation, its start
and end time, every measured value next to its limit and the comparison that fails, and the flash
area or pattern area in pixels and as a share of the region it was measured in, with the window
position when the region is a window. A time SHALL be given in seconds and as an exact fraction
of seconds.

#### Scenario: A luminance flash fails ITU-R BT.1702-3

- **WHEN** a video has 8 luminance transitions within one second over 25.19% of the frame
  from 67/30 s (about 2.23 s) to 3.5 s
- **THEN** the failure names the clause, the flash limit, 8 transitions against a limit of more
  than 6, and the flash area in pixels and as the share 0.2519 of the frame, against a limit of
  more than 0.25

#### Scenario: A failure inside a WCAG window

- **WHEN** a failure is measured inside a 341 x 256 window at column 800 and row 400
- **THEN** the failure gives the window's position and size and the share of the window

### Requirement: A pattern failure says what the pattern check found

A pattern failure SHALL give the onset, pixels with even stripes and shortest and longest
stripe periods. Each period SHALL give pixels and cycles per degree at the fine end
(`cycles_per_degree`) and coarse end (`cycles_per_degree_at_coarse_end`). By default and at
a size shown at, these SHALL use the nearest and farthest default distances respectively.
A stated screen SHALL use its distance or the ends of its range, with the coarse figure null for a
width and height seen from one distance.

#### Scenario: What the pattern check found

- **WHEN** a stationary pattern of upright stripes with a period of 10 pixels fails
- **THEN** the failure gives the stripe period of 10 pixels as its shortest and its longest, the
  pixels with even stripes, and when the pattern came on screen

#### Scenario: Two figures under the default viewing condition

- **WHEN** a report under the default viewing condition holds a pattern failure whose periods
  of 9.9375 and 20 pixels are 5.690 and 2.827 cycles per degree from the nearest distance and
  17.071 and 8.482 from the farthest
- **THEN** the JSON report gives the four figures, the farthest as
  `cycles_per_degree_at_coarse_end`
- **AND** the HTML report says "2.83 to 5.69 cycles per degree from the nearest viewing
  distance, 8.48 to 17.07 from the farthest"

#### Scenario: Two figures on a screen stated by its diagonal

- **GIVEN** a screen stated by its diagonal
- **WHEN** the report gives a stripe period
- **THEN** the fine figure uses the picture of the video's shape at that diagonal
- **AND** the coarse figure uses the video fitted to a 16:9 screen of the same diagonal turned
  the other way

#### Scenario: A diagonal of 24 inches

- **WHEN** a 640 by 360 video with stripes of 10 pixels a pair is checked with
  `--screen 24in --distance 70cm`
- **THEN** the JSON report gives 1.472 cycles per degree and 2.616 as
  `cycles_per_degree_at_coarse_end`
- **AND** the HTML report says "1.47 cycles per degree on the picture of the video's shape,
  2.62 on a 16:9 screen turned the other way"

#### Scenario: One figure for a screen stated by width and height

- **WHEN** a pattern fails for a screen stated by its width and height, seen from one distance
- **THEN** `cycles_per_degree_at_coarse_end` is null and the HTML report gives one figure in
  cycles per degree

#### Scenario: Periods that do not fit the viewing condition

- **WHEN** a stripe period of a pattern failure lacks the figure at the coarse end under the
  default viewing condition, at a size shown at or for a screen stated by its diagonal, or gives
  one for a screen stated by its width and height
- **THEN** the report is refused

#### Scenario: Two figures over a range of distances

- **WHEN** a 640 by 360 video with stripes of 10 pixels a pair is checked with
  `--screen 480x270mm --distance 500mm..864mm`
- **THEN** the HTML report says "1.16 cycles per degree from the nearest viewing distance, 2.01
  from the farthest"
- **AND** with `--screen 24in --distance 35cm..70cm` it says "0.74 cycles per degree from the
  nearest viewing distance on the picture of the video's shape, 2.62 from the farthest distance on
  a 16:9 screen turned the other way"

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

#### Scenario: A red flash that moves

- **WHEN** the count over the whole frame found a red flash
- **THEN** the JSON report gives a failure of kind `red_flash` with the limit `moving_flashes`

### Requirement: End before start is refused

The report SHALL refuse to be written when a failure, a warning or a stretch of the transition
count ends before it starts.

#### Scenario: A failure ends before it starts

- **WHEN** a failure starts at 3 s and ends at 2 s
- **THEN** no report is written and the error names the rule set

### Requirement: Warnings are apart from the verdict

Each rule set's entry SHALL list its warnings apart from its failures, such as extended flashing,
the use of the NHK/JBA relaxed tier and the pattern warnings, each with its clause, time span and
the area it is about against its area limit. An uncounted pattern SHALL also give its pixels whose
stripes do not continue to the next line and those whose stripes cross like a checkerboard. A
warning SHALL NOT change the verdict, as ADR 0035 decides.

#### Scenario: Extended flashing in a passing video

- **WHEN** a video passes ITU-R BT.1702-3 and flashes near the limit for 6 s
- **THEN** the entry has verdict `pass` and one warning of kind extended flashing with its time
  span

#### Scenario: Extended flashing on a small area

- **WHEN** 2% of the frame flashes over the count limit for 6 s and the video passes ITU-R BT.1702-3
- **THEN** the warning gives 2% of the frame against the area limit of 25%, which it is not over

#### Scenario: A pass through the relaxed tier

- **WHEN** 100% of the frame flashes 4 times per second under the NHK/JBA guideline and stays
  within every limit of the relaxed tier
- **THEN** the entry has verdict `pass` and one warning of kind relaxed tier, clause
  "rule 1 (3)", with 100% of the frame against the limit of more than 25%

### Requirement: Transition count over time

Each rule set's entry SHALL give, per kind of flash, the stretches of time in which the count the
rule set compares with its limit was above zero, with that count. The count is the number of
transitions within the last second that the rule set's flash area reached. The entry SHALL also
give, per kind it counts, the count above which the rule set fails and, for a kind with a relaxed
tier, the count above which the tier applies.

#### Scenario: A stretch of flashing

- **WHEN** the count of luminance transitions is 4 from 1 s to 2 s and zero elsewhere
- **THEN** the entry lists one luminance stretch with `start` 1 s, `until` 2 s and the count 4

#### Scenario: The limit of a passing rule set

- **WHEN** ITU-R BT.1702-3 passes and counts luminance and red flashes
- **THEN** its entry gives the count limit 6 for luminance flashes and 6 for red flashes, each
  with the effect `fails`

#### Scenario: The relaxed tier of the NHK/JBA guideline

- **WHEN** an entry of the NHK/JBA guideline is written
- **THEN** it gives for luminance flashes the limit 6 with the effect `relaxed_tier` and the
  limit 10 with the effect `fails`, for red flashes 6 with `fails`, and for scene changes 3 with
  `fails`

#### Scenario: One count for two limits

- **WHEN** an entry of the NHK/JBA guideline is drawn as a chart
- **THEN** the chart has one line at 6, labelled as the start of the relaxed tier for luminance
  flashes and the limit for red flashes

### Requirement: Clashing counts are refused

The report SHALL refuse to be written when an entry gives two count limits with the same kind and
effect, or two stretches of one kind that overlap.

#### Scenario: Two limits for one kind

- **WHEN** an entry gives two count limits for luminance flashes, both with the effect `fails`
- **THEN** no report is written and the error names the rule set

#### Scenario: Overlapping stretches

- **WHEN** an entry gives a luminance stretch from 1 s to 2.5 s and another from 2 s to 4 s
- **THEN** no report is written and the error names the rule set

### Requirement: Viewing condition recorded

The report SHALL record the viewing condition and whether the user stated it or seizurecheck used its
default. A default condition SHALL carry the values it assumes: the display size in CSS pixels
and the nearest and the farthest viewing distance for patterns in picture heights. A stated
condition SHALL carry the screen and the distance in the user's units and numbers, the diagonal
in millimetres when given, and the picture's width and height and the distance in millimetres to
the micrometre.

#### Scenario: No viewing condition was stated

- **WHEN** the user stated no viewing condition
- **THEN** the report records the source `default`, a display of 1920 x 1080 CSS pixels, a
  nearest pattern viewing distance of 3 picture heights and a farthest one of 9

#### Scenario: The user stated a viewing condition

- **WHEN** the user stated a screen of `121x68cm` seen from `2.5m`
- **THEN** the report records the source `stated`, the screen `121x68cm`, no diagonal, a picture
  of 1,210 by 680 mm, the distance `2.5m` and 2,500 mm

#### Scenario: The user stated a diagonal

- **WHEN** the user stated a screen of `23in` seen from `71cm` for a 16:9 video
- **THEN** the report records the screen `23in`, a diagonal of 584.2 mm, a picture of 509.175 by
  286.411 mm, the distance `71cm` and 710 mm

### Requirement: Versions recorded

The report SHALL give the tool version, and each rule set's entry SHALL give its analysis
version. Refer to
ADR 0032 (`docs/adr/0032-tool-version-and-analysis-version-per-standard.md`).

#### Scenario: Versions in a report

- **WHEN** seizurecheck 0.1.0 writes a report with the ITU-R BT.1702-3 rule set at analysis version 3
- **THEN** the report gives the tool version `0.1.0` and that entry gives analysis version 3

### Requirement: Input file identified without its location

The report SHALL identify the input file by its file name without any directory, its size in
bytes and its SHA3-256 fingerprint as 64 lowercase hexadecimal digits. It SHALL also give the
video's frame size, duration and colour description. A file name that holds a directory
separator SHALL be refused.

#### Scenario: A file is identified

- **WHEN** the input file is `clip.mp4` of 1,048,576 bytes
- **THEN** the report gives the name `clip.mp4`, the size 1048576 and the fingerprint as 64
  lowercase hexadecimal digits

#### Scenario: A path is given as the file name

- **WHEN** the file name given to the report is `/home/user/clip.mp4` or `videos\clip.mp4`
- **THEN** no report is written and the error says the name holds a directory

### Requirement: Identical input gives identical bytes

Two reports built from equal input SHALL be byte for byte identical on every platform. The JSON
SHALL hold no time of the run, no absolute path and no value that depends on the machine, and
its keys SHALL come in a fixed order.

#### Scenario: The same analysis twice

- **WHEN** the same analysis result is written as JSON twice, on Linux and on Windows
- **THEN** the two documents are equal byte for byte

### Requirement: No video is called safe

The report and its schema SHALL NOT use the words "safe" or "unsafe" in any key, value or
description. Refer to
ADR 0007 (`docs/adr/0007-definite-verdict-per-standard-and-version.md`).

#### Scenario: A video passes every rule set

- **WHEN** a video passes every rule set
- **THEN** neither the JSON report nor the schema contains the word "safe" or "unsafe"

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
that pass and fail and, for each rule set in the order analysed, by its short name, its verdict and, for a fail, its
first failure in numbers: what failed, the measurement against the limit, the share of the area
and the time span.

#### Scenario: Two rule sets fail and one passes

- **WHEN** a video fails ITU-R BT.1702-3 with 8 luminance transitions in one second over 25.2%
  of the frame, fails WCAG 2.2 Success Criterion 2.3.1, and passes the NHK/JBA guideline
- **THEN** the summary comes before the first rule set's details and says "2 fail, 1 passes"
- **AND** the ITU-R line says the video fails with 8 transitions in one second against a limit of
  more than 6, over 25.2% of the frame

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

The HTML report SHALL embed the still frames the caller passes for a failure next to that failure.
The outline on each SHALL be the display focus where there is one, else the window the area was
measured in, else the flash area, or the pattern area for a pattern failure. The report SHALL refuse
a still frame for a failure that does not exist, one whose pixel data does not match its size, and
one whose outline reaches outside it.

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
display and viewing distances the verdicts assume and that stating the real screen and distance
gives verdicts for that viewing condition. When the user stated the viewing condition, the report SHALL show
it without the warning. Refer to ADRs 0021, 0339 and 0431.

#### Scenario: Default viewing condition

- **WHEN** the user stated no viewing condition
- **THEN** the report warns that the verdicts assume a 1920 x 1080 CSS-pixel display and patterns
  seen from 3 to 9 picture heights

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

### Requirement: Evidence notes

Each rule set's entry SHALL list the evidence notes of its limits, each with an identifier, the
sentence a reader sees and the decision record with the sources. The HTML report SHALL print them
with the rule set. Refer to ADR 0069
(`docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md`).

#### Scenario: The red distance

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry lists the evidence note `red-distance-has-thin-evidence` with ADR 0016

### Requirement: The window of a rule set

A rule set's entry SHALL give its main window in frame pixels, or none for the whole frame.
It SHALL list extra windows of a stated screen in `other_windows`, which is empty where there are none.
Each window SHALL give its 10 degree field's area in whole pixels as `field_pixels`. The
area limit SHALL express the rule's share of that field as a share of the window's pixels.
HTML SHALL give each window's size and the pixel count of its field.

#### Scenario: WCAG under the default viewing condition

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 without a stated screen or a size
  shown at
- **THEN** the entry gives a window of 341 by 256 pixels that holds a field of 87,296 pixels
- **AND** the HTML report says "Window of the area limit: 341 x 256 pixels of the frame, holding
  a 10 degree field of 87,296 pixels that the limit is a share of."

#### Scenario: A window larger than its field

- **WHEN** a 64 by 36 video flashes in every pixel under WCAG 2.3.1 without a stated screen or a
  size shown at, so that the field is 11.37 by 8.53 pixels, 96.996 in all
- **THEN** the entry gives a window of 12 by 9 pixels that holds a field of 96 pixels
- **AND** the failure's area is 100% of the window's 108 pixels against a limit of 24 of them,
  and the summary reads "100% of a 12×9 px window (max 22.222222%)"

#### Scenario: A rule set on the whole frame

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry gives no window

#### Scenario: WCAG on a stated screen

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 for a screen of 509 by 286 mm seen
  from 711 mm
- **THEN** the entry gives a window of 469 by 352 pixels with `field_pixels` of 164,660
- **AND** `other_windows` holds a window of 369 by 470 pixels with `field_pixels` of 173,343
- **AND** the HTML report joins both windows with " and " and says a frame fails when it fails in
  any of them

#### Scenario: Three or more windows

- **WHEN** a rule set reports three or more windows of the area limit
- **THEN** the HTML report puts "; and " before the last window and "; " between all the others,
  because each window's description contains a comma
- **AND** it says a frame fails when it fails in any of them

### Requirement: A count can be a lower bound

A measured value SHALL say when it is a lower bound, because the analysis stopped counting there or
can have missed transitions.

#### Scenario: A count that stopped at the limit

- **WHEN** the analysis counted transitions up to one more than the limit of 6 and stopped
- **THEN** the measurement gives 7 and says that it is a lower bound

#### Scenario: A flash of twelve a second

- **WHEN** the whole frame flashes between black and white 12 times a second for two seconds
- **THEN** the measurement gives 24 and says that it is no lower bound

### Requirement: A window past the edge of the frame

A window that reaches past the edge of the frame SHALL give its position inside the frame and keep
the pixels of the whole window as the region the share is taken of. The summary and HTML SHALL
identify the whole window and its pixel count as the basis of the percentage. The HTML details
SHALL label the size and position of the portion inside the frame separately.

#### Scenario: A window larger than the frame

- **WHEN** a window of 2,000 by 2,000 pixels is measured on a 1920 by 1080 frame
- **THEN** the failure gives the part of the window inside the frame as its position and size
- **AND** the share is taken of the 4,000,000 pixels of the whole window
- **AND** the summary and HTML describe the share as a percentage of those 4,000,000 pixels
- **AND** the HTML identifies 1920 by 1080 as the portion inside the frame

### Requirement: What the counts cover

Each entry SHALL identify whole-video or failures-only count coverage. The CLI SHALL report
nonzero counts for every reported frame, including passing frames, with whole-video coverage.
Flash counts SHALL be the largest run count supported by the rule's required area or viewing
window. For per-transition area admission, each counted transition SHALL have passed admission.
Scene-change counts SHALL count admitted runs. Zero stretches SHALL be omitted.

#### Scenario: A passing video approaches the limit

- **WHEN** six area-qualified alternating transitions enter then leave a one-second window
- **THEN** the count rises through one to six and falls through five to one
- **AND** the entry has whole-video coverage and a passing verdict

#### Scenario: An isolated pixel flashes

- **WHEN** transitions occur only on one pixel and do not meet the required area
- **THEN** they produce no nonzero count stretch

#### Scenario: Counts known only for the failures

- **WHEN** a report producer supplies only failure counts
- **THEN** the entry identifies failures-only coverage
- **AND** HTML explains the missing below-limit counts

#### Scenario: Counts of the whole video

- **WHEN** the analysis knows the count for the whole video
- **THEN** the entry says that its stretches cover the whole video

### Requirement: A measurement in words

The HTML report SHALL show a measurement as the measured value, the limit and the condition that
fails, in words such as "7 transitions in one second (the limit is 6; more than 6 fails)".

#### Scenario: A measurement against its limit

- **WHEN** a failure counted at least 7 transitions in one second against a limit of more than 6
- **THEN** the report shows "at least 7 transitions in one second (the limit is 6; more than 6
  fails)"

### Requirement: The photometric model of a verdict

Each rule set's entry SHALL name the photometric model its verdict measured the video with: the
curve from code values to light and the white or peak of that curve in cd/m2, and for the curve
`png_gamma` the value of the `gAMA` chunk in `stated_gamma`. For a file measured on several
displays it is the display the file states, and the entry SHALL list the others. The HTML report
SHALL show them with the verdict.

#### Scenario: SDR video under ITU-R BT.1702-3

- **WHEN** an SDR video is analysed under ITU-R BT.1702-3
- **THEN** the entry names the BT.1886 curve with white at 200 cd/m2

#### Scenario: A stated display gamma of 2.2

- **WHEN** a file that states a display gamma of 2.2 is analysed
- **THEN** the entries of ITU-R, WCAG, the Trace proposal and NHK/JBA name the curve `gamma22`
  with white at 200 cd/m2, which the HTML report shows as a display with a gamma of 2.2
- **AND** they list the BT.1886 curve in `also_measured_with`
- **AND** the entries of Ofcom and ISO 9241-391 name Ofcom's voltage table with white at
  200 cd/m2 and list no other display

#### Scenario: A stated display gamma of 2.8

- **WHEN** a file that states a display gamma of 2.8 is analysed
- **THEN** the entries of ITU-R, WCAG, the Trace proposal and NHK/JBA name the curve `gamma28`
  with white at 200 cd/m2 and list the BT.1886 curve in `also_measured_with`

#### Scenario: A PNG that states a gamma

- **WHEN** an animated PNG that states 55,556 in its `gAMA` chunk is analysed
- **THEN** every entry names the curve `png_gamma` with white at 200 cd/m2 and `stated_gamma`
  55,556, which the HTML report shows as a display with a power of 1.8, for the gamma 0.55556
  the PNG states
- **AND** it lists the sRGB curve in `also_measured_with`

#### Scenario: PQ content

- **WHEN** PQ content is analysed under any rule set
- **THEN** the entry names the PQ curve with its peak at 10,000 cd/m2

### Requirement: Pattern failures and warnings in the report

A failure SHALL be of kind stationary pattern or changing pattern when a regular pattern broke a
limit, with the stripe pairs measured against the pairs the rule set needs, and the pattern's
area as a share of the frame against the rule set's limit. A warning SHALL be of kind patterns
that add up, uncounted pattern, flowing pattern or short pattern.

#### Scenario: A stationary pattern fails ITU-R BT.1702-3

- **WHEN** a failure of kind stationary pattern has 42 stripe pairs against 6 or more and covers
  44.2% of the frame
- **THEN** the JSON names `stationary_pattern` and `stripe_pairs` with the comparison `at_least`,
  and the HTML report says "42 light-dark pairs of stripes (the limit is 6; 6 or more fails)" and
  "Pattern area: 44.2% of the frame"

### Requirement: Each rule set says whether its text has a pattern rule

Each rule set's entry SHALL say whether its text has a pattern rule, and the HTML report SHALL
say of a rule set without one that its verdict says nothing about patterns.

#### Scenario: WCAG 2.3.1 has no pattern rule

- **WHEN** a report holds the entry of WCAG 2.3.1
- **THEN** its `pattern_rule` is false, and the HTML report says "The text has no pattern rule,
  so this verdict says nothing about patterns."

### Requirement: A report says which time range it covers

The JSON report SHALL hold `time_range`: null when its verdicts cover the whole file, otherwise
`from` and `to` of the range and the margins read before and after it. `video.duration` SHALL be
null when decoding stopped after the range, before the end of the file.

#### Scenario: A report of a time range

- **WHEN** a report covers the time range from 1 s to 7 s, read from 1.066 s before it
- **THEN** its `time_range` holds `from` 1 s, `to` 7 s, `margin_before` 1.066 s and
  `margin_after` 0 s

#### Scenario: A report of the whole file

- **WHEN** a report covers the whole file
- **THEN** its `time_range` is null

### Requirement: The HTML report of a time range

The HTML report of a time range SHALL say near its top that only part of the file was checked,
from when to when, from where seizurecheck read, `margin_before` before `from`, so that the
flashes and patterns just before the range count, that each verdict covers this time range only,
and that a check of the whole file can give another result there. It SHALL list the range and its
margins among its facts. The HTML report of the whole file SHALL say nothing about a time range.

#### Scenario: The note near the top

- **WHEN** an HTML report covers the time range from 1 s to 7 s, read from 0 s
- **THEN** it says "Only part of the file was checked: from 0:01.00 to 0:07.00. seizurecheck read
  from 0:00.00, so that the flashes and patterns just before the range count."

### Requirement: Nothing outside the time range

A report SHALL refuse a time range that a failure, a warning or a stretch of the count reaches
outside, and a time range that does not end after it starts.

#### Scenario: A failure before the range

- **WHEN** a report with a failure from 2.23 s is given the time range from 3 s
- **THEN** the report is refused and names the rule set of the failure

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

### Requirement: A failure for luminance flashes says how many of its transitions are balanced

A failure for luminance flashes with balanced transitions SHALL give, in `balanced_transitions`,
the transitions of the pixels of its flash area added up over its frames, how many of them are
balanced, and the second number divided by the first. Every other failure SHALL give null there.
The numbers SHALL NOT change any other part of a failure. See ADR 0158
(`docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`).

#### Scenario: A failure with balanced transitions

- **WHEN** a failure for luminance flashes has 2,400,000 transitions of which 1,464,000 are
  balanced
- **THEN** its `balanced_transitions` holds `transitions` 2400000, `balanced` 1464000 and
  `share` 0.61

#### Scenario: A red flash

- **WHEN** a failure is for red flashes
- **THEN** its `balanced_transitions` is null

### Requirement: No failure of another kind carries balanced transitions

A report SHALL NOT be written when a failure that is not for luminance flashes carries balanced
transitions.

#### Scenario: The numbers on another kind

- **WHEN** a failure for red flashes is given balanced transitions
- **THEN** no report is written and the error names the rule set

### Requirement: A failure that names an interpretation without resting on it says so in words

Under a failure that names interpretations and does not rest on them alone, the HTML report SHALL
give the words of each of those interpretations. Where the failure has balanced transitions, the
report SHALL first say what share of the failure's transitions is balanced, in percent with at
most one decimal, rounded down. Under a failure that names no interpretation the HTML report
SHALL say nothing about balanced transitions. The report SHALL NOT say that a failure is motion.

#### Scenario: Most transitions are balanced

- **WHEN** a failure has 1,464,000 balanced transitions of 2,400,000 and names the interpretation
  `motion-counts-as-flashing`
- **THEN** the HTML report says under the failure that 61% of the transitions of this failure
  are balanced, followed by the words of the interpretation, which end "The still frames of this
  report show which it is."

#### Scenario: Few transitions are balanced

- **WHEN** a failure has 7,800 balanced transitions of 390,000 and names no interpretation
- **THEN** the HTML report says nothing about balanced transitions under it

#### Scenario: A share just under the whole

- **WHEN** 9,999 of 10,000 transitions are balanced
- **THEN** the share reads 99.9%, not 100%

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

### Requirement: The area of a warning in words

The HTML report and the summary SHALL show a warning's area against the area limit without
saying what fails, because a warning changes no verdict. They SHALL name the area of an
extended-flashing warning the area near the limit.

#### Scenario: The area of a warning

- **WHEN** a pass through the relaxed tier of the NHK/JBA guideline covers the whole frame
- **THEN** the report says "Area: 100% of the frame (the area limit is 25%)." and does not say
  that more than 25% fails

#### Scenario: The area of extended flashing

- **WHEN** an extended-flashing warning of ISO 9241-391 covers the whole frame
- **THEN** the report says "Area near the limit: 100% of the frame (the area limit is 25%)."

### Requirement: Decision records linked at the release

The HTML report SHALL link each interpretation and evidence note to its decision record at the
release tag `v<version>` when the program was built by `cargo xtask dist`, and on `main` for any
other build. Refer to ADR 0161
(`docs/adr/0161-a-release-links-the-decision-records-at-its-tag.md`).

#### Scenario: A release archive

- **WHEN** `cargo xtask dist` builds version 1.2.3
- **THEN** the HTML report of that program links its records under `blob/v1.2.3/docs/adr/`

#### Scenario: A development build

- **WHEN** the program is built without `cargo xtask dist`
- **THEN** the HTML report links its records under `blob/main/docs/adr/`

### Requirement: Interpretations relied on and their lenient readings

Each rule set's entry SHALL list every interpretation its verdict relied on, with its
identifier, a title, the reading seizurecheck applies, its record and whether its lenient reading is
evaluated, applied, not evaluated or not there to test. That reading SHALL be the one in ADR
0165's table, or for an interpretation of the decoder the one its code gives. The report SHALL refuse a failure or warning that names one its
entry lacks. Refer to ADR 0014, ADR 0165 and ADR 0166.

#### Scenario: The reading seizurecheck applies

- **WHEN** a rule set relied on `red-flash-by-the-iso-definition`
- **THEN** its interpretation in the JSON report has `applied_reading` "ISO's red flash
  definition, within the limits of luminance flashes"

#### Scenario: A failure names an interpretation the rule set does not list

- **WHEN** a failure or a warning names an interpretation that its rule set's entry does not list
- **THEN** no report is written and the error names the rule set and the interpretation

#### Scenario: A failure rests on a reading that is not evaluated

- **WHEN** a failure rests on an interpretation that its entry does not class as evaluated
- **THEN** no report is written and the error names the rule set and the interpretation

### Requirement: A failure says what the lenient readings do to it

Each failure SHALL give the interpretations it rests on, whether the lenient readings remove it
together, and the readings evaluated and not evaluated for it. Each rule set SHALL give its verdict
under the lenient readings. The sentences of the HTML report SHALL name each interpretation by the
reading seizurecheck applies, with its identifier in parentheses. Refer to ADR 0165 and ADR 0166.

#### Scenario: A failure rests on an interpretation alone

- **WHEN** the report is given a red flash failure of ITU-R BT.1702-3 that rests on the
  interpretation `red-flash-by-the-iso-definition`
- **THEN** the report writes that the failure rests on it alone, and the HTML report says that
  under its lenient reading seizurecheck would not report it: "ISO's red flash definition, within the
  limits of luminance flashes (red-flash-by-the-iso-definition)"

#### Scenario: A failure marked as resting on no interpretation it names

- **WHEN** a failure's `rests_on_interpretation` disagrees with its `rests_on`
- **THEN** no report is written and the error names the rule set

#### Scenario: A verdict under the lenient readings against the failures

- **WHEN** a rule set's verdict under the lenient readings is a pass and one of its failures
  remains under them, or it is a fail and every failure is removed
- **THEN** no report is written and the error names the rule set

#### Scenario: A failure that remains

- **WHEN** a failure remains under every evaluated reading
- **THEN** the HTML report names the readings seizurecheck does not evaluate for it, each by the
  reading seizurecheck applies with its identifier, and says the failure can still rest on one of them

#### Scenario: A rule set under the lenient readings

- **WHEN** a rule set fails and every failure is removed under the lenient readings
- **THEN** the HTML report says the video would pass under the lenient readings seizurecheck
  evaluates for this rule set, and that the verdict is the one of the readings seizurecheck applies

### Requirement: A failure for scene changes gives its limit with its count

The HTML report SHALL give a failure for scene changes its limit with its count, and its area
against the share of the frame that makes a frame a scene change, with no "Limit:" line.

#### Scenario: A failure for scene changes

- **WHEN** the whole frame changes in at least 4 scene changes within one second
- **THEN** the report says "at least 4 scene changes in one second (the limit is 3; more than 3
  fails)" and "100% of the frame (80% or more makes a frame a scene change)"
- **AND** it does not say "Limit: scene changes"

### Requirement: A relaxed-tier warning speaks of its own time span

A relaxed-tier warning SHALL say that the flashing of its time span stays within the limits only
under the relaxed tier. It SHALL NOT speak of the video, because other flashing can fail it.

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** one span of a video stays within the limits only under the relaxed tier of the NHK/JBA
  guideline and another span fails it
- **THEN** the verdict is a fail and the warning says that the flashing in its time span stays
  within the limits only under the tier of this rule set that allows more flashes for a short time
- **AND** the warning does not say that the video passes

### Requirement: The HTML report points at its own still frames

Where the words of an interpretation name the HTML report, the HTML report SHALL name itself as
"this report", under a failure and in its list of interpretations. The JSON report SHALL keep the
words as the analysis gives them; the summary does not give them.

#### Scenario: The motion note in the HTML report

- **WHEN** a failure names `motion-counts-as-flashing`
- **THEN** the HTML report ends its words with "The still frames of this report show which it is."
- **AND** the JSON report ends them with "The still frames of the HTML report show which it is."

### Requirement: The HTML report links what a pass does not cover

After what seizurecheck does not check, the HTML report SHALL say that these are not the only cases a
pass does not cover, and link the page `docs/what-a-pass-does-not-cover.md` at the same Git
reference as the decision records, whatever the verdicts. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A report with something not checked

- **WHEN** an HTML report of a development build is given regular patterns as not checked
- **THEN** it says "seizurecheck does not check regular patterns yet, so a pass says nothing about
  them. These are not the only cases a pass does not cover. The page what a pass does not cover
  lists every known one.", with the page's name linked to
  `https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md`

#### Scenario: A pass and a fail

- **WHEN** one report holds only passing rule sets and another holds failing ones
- **THEN** both say the same and link the page

#### Scenario: Nothing not checked

- **WHEN** a report is given nothing as not checked
- **THEN** the HTML report still says that the page lists every known case a pass does not cover,
  and links it

#### Scenario: A release build

- **WHEN** `cargo xtask dist` builds version 1.2.3
- **THEN** the HTML report links the page under `blob/v1.2.3/`

### Requirement: The JSON report names the page of what a pass does not cover

The JSON report SHALL give the path of the page of what a pass does not cover, from the repository
root, in `what_a_pass_does_not_cover`, the same for every build. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: Any JSON report

- **WHEN** any JSON report is written
- **THEN** it gives `"what_a_pass_does_not_cover": "docs/what-a-pass-does-not-cover.md"`

### Requirement: The page has a row for every lenient applied reading

The page of what a pass does not cover SHALL have a row, in its group of readings that can pass
what another reading fails, for each interpretation the code classes as applied reading is the
lenient one, with the rule sets the code gives that class under. A test SHALL fail when it does
not. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A reading becomes the lenient one

- **WHEN** a change classes an interpretation's applied reading as the lenient one and adds no row
  for it to the page
- **THEN** a test in `crates/seizurecheck-core/tests/rule_set.rs` fails and names the interpretation

#### Scenario: Other rule sets

- **WHEN** the row names other rule sets than the code gives the class under
- **THEN** the test fails

### Requirement: The page has a row for everything a report names as not checked

The page of what a pass does not cover SHALL have a row, in its group of what seizurecheck does not
look for, for each entry a report can name as not checked, and its rows SHALL name only
interpretations the code has. A test SHALL fail when either does not hold.

#### Scenario: A new thing not checked

- **WHEN** a change adds an entry to what a report names as not checked and no row to the page
- **THEN** a test fails and names the entry

#### Scenario: An interpretation that does not exist

- **WHEN** a row names an identifier in backticks that no rule set has as an interpretation
- **THEN** a test fails and names it

### Requirement: The report names the slots of the frame rate that hold no frame

When the decoder reports slots of the frame rate that hold no frame, the JSON report SHALL give
them in `video.empty_frame_slots`, and the summary and the HTML report SHALL say how many there
are, where they are, and that a pass says nothing about them. No verdict SHALL change. Why:
`docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`.

#### Scenario: A frame missing from a constant rate

- **WHEN** a user checks a file of 25 frames per second that lacks its frame at 200 ms
- **THEN** the verdicts are those of the frames it has, and the summary says that one slot of the
  grid of 25 frames per second holds no frame, at 0:00.20

#### Scenario: Every slot holds a frame

- **WHEN** a user checks a file whose frames fill every slot of its rate
- **THEN** `video.empty_frame_slots` is null and neither report mentions slots

### Requirement: The report names a format that states no length

When the decoder notes unstated length, the JSON report SHALL give `video.unstated_length`.
The summary and HTML SHALL say that seizurecheck has no verified total length or frame count for
the selected video stream. They SHALL say that a cut at a frame boundary can look complete or,
when the decoder noted a hole in display order near the end, how many frames the hole leaves
out. No verdict SHALL change.

#### Scenario: A stream cut after a picture shown later

- **WHEN** a user checks an H.264 elementary stream cut so that two pictures are missing near its
  end
- **THEN** the verdicts are those of the frames it has, the summary says that the order its frames
  are shown in skips 2 frames near its end, and `video.unstated_length.missing_at_the_end` is 2

#### Scenario: A complete elementary stream

- **WHEN** a user checks a complete H.264 elementary stream
- **THEN** the summary says that a file cut at a frame boundary can look complete, and
  `video.unstated_length.missing_at_the_end` is null

#### Scenario: A file that states its length

- **WHEN** a user checks a non-fragmented MP4 file
- **THEN** `video.unstated_length` is null and neither report mentions the length

#### Scenario: A fragmented MP4 with no stated total duration

- **WHEN** a user checks a fragmented MP4 without a stated total duration that ends at a
  fragment boundary
- **THEN** the verdict covers its decoded frames and `video.unstated_length.missing_at_the_end`
  is null

#### Scenario: A fragmented MP4 cut with its movie-wide duration intact

- **WHEN** a user checks a fragmented MP4 cut at a fragment boundary that retains a nonzero
  Movie Extends Header
- **THEN** the summary and HTML say that the selected video stream has no verified total
  length or frame count, and `video.unstated_length.missing_at_the_end` is null

### Requirement: The report names the start that was left out

When the decoder left out the start of a video, the JSON report SHALL give `video.start_left_out`
with `length`, from the earliest picture time the file states to the first frame analysed, or null
where the file states none or has an edit list, and `certain`, false where the decoder cannot tell
whether pictures were left out. Otherwise it SHALL be null. The HTML report SHALL say the same as the
summary under its counts. No verdict SHALL change.

#### Scenario: An H.264 transport stream cut inside a group

- **WHEN** a user checks an H.264 transport stream at 25 frames per second whose first frame
  analysed comes 11 frames after the first picture it holds
- **THEN** `video.start_left_out.length` is 11/25 s and `certain` is true, and the HTML report says
  under its counts that the first 0:00.44 of the video was left out

#### Scenario: A whole stream

- **WHEN** a user checks a stream that starts with an IDR picture
- **THEN** `video.start_left_out` is null and the HTML report does not mention a start left out

### Requirement: Count saturation is disclosed

Each count stretch SHALL state whether its count is a lower bound. A count SHALL be exact
under the applied reading unless the analysis says that the real one can be higher.
HTML SHALL disclose saturation and qualify its highest count with "at least" when any series saturates.
Counts SHALL follow frame judgements, cover only reported frames and end at the next frame's
start or stated video end. Without a stated end, the last frame's start SHALL end the timeline.

#### Scenario: The retained history fills

- **WHEN** an ITU-R flash count goes past seven with more transitions arriving
- **THEN** the timeline reports eight, nine and so on, each exact
- **AND** the verdict remains unchanged

#### Scenario: A reported time range

- **WHEN** analysis reads margins around a requested range
- **THEN** its chart contains only reported frames, with counts informed by the margins

#### Scenario: The range ends between frame timestamps

- **WHEN** a 30 fps video's reported range ends at 0.61 s while the count is nonzero
- **THEN** the mapped stretch ends at exactly 0.61 s
- **AND** the report passes time-range validation

### Requirement: A failure can name a display focus separately from its measured area

A failure SHALL have an optional `focus`, as a rectangle with `x`, `y`, `width`
and `height` in source-frame pixels. A reported Trace failure SHALL name its first-frame
display focus; other failures SHALL serialize null. This field SHALL NOT replace or alter
`area.region`, the measured area or its limit.

#### Scenario: Trace JSON and HTML agree

- **WHEN** a Trace failure has focus at column 111, row 41 with width and height 41
- **THEN** JSON names those four values in `focus`
- **AND** the first-frame HTML still outlines the same rectangle and calls it a display focus
- **AND** its area region remains `whole_frame`

#### Scenario: A report without a display focus

- **WHEN** a WCAG or broadcast-rule failure is reported
- **THEN** `focus` is null and the existing still outline is retained

### Requirement: Run dating discloses the uncomputed stricter reading

The JSON and HTML reports SHALL explain the prior-transition consequence of first-member run
dating in `runs-in-a-half-open-second`, as decided in ADR 0263. They SHALL distinguish the
uncomputed stricter window-local reading from the evaluated direction-never-expires lenient
reading, without claiming case-specific dependence of a pass on the earlier transition.

#### Scenario: A prior rise dates the first run outside the burst's second

- **WHEN** the issue 186 sequence passes with a prior same-direction rise
- **THEN** JSON and HTML explain that a burst's first change adds no run inside the counting second
  when it continues a run dated before that second
- **AND** they state that counting each second from its own transitions is not evaluated
- **AND** the evaluated lenient reading still means that a direction never expires

#### Scenario: The same burst without the prior rise fails

- **WHEN** the issue 186 burst is analysed without the prior rise
- **THEN** the five applicable regression rule sets still fail
- **AND** the same interpretation disclosure appears as an explanation of the applied rule,
  without asserting that this input contains the prior-transition case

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

### Requirement: The HTML report says what a flash is

The HTML report SHALL say, before the details of the rule sets, that two transitions, one up and
one down in luminance or into and out of saturated red, make one flash, and how many
interpretations the verdicts rest on, each counted once. The summary leaves both to the reports.

#### Scenario: The sentence on flashes

- **WHEN** an HTML report is written
- **THEN** it says "Two transitions, one up and one down in luminance or into and out of
  saturated red, make one flash."

#### Scenario: The count of interpretations

- **WHEN** an HTML report is written for rule sets whose verdicts rest on 51 interpretations
- **THEN** it says "The verdicts rest on 51 interpretations, each listed under its rule set."

### Requirement: Each rule set gets its own verdict and the report gives none across them

The report SHALL give one entry per analysed rule set, in the order the command passes them, which
is the order of `RULE_SETS`: WCAG 2.2 SC 2.3.1, Trace 2024 proposal, ISO 9241-391:2016,
ITU-R BT.1702-3, Ofcom 2017, NHK/JBA 2020. Each SHALL have its identifier, its short name, its name, its edition, whether it is a standard or a proposal, and its verdict `pass`
or `fail`. Each rule set SHALL appear at most once. The report SHALL NOT hold a verdict across rule
sets.

#### Scenario: Two rule sets disagree

- **WHEN** a video fails WCAG 2.2 Success Criterion 2.3.1 and passes ITU-R BT.1702-3
- **THEN** the report has one entry with verdict `fail` and one with verdict `pass`
- **AND** the report has no field that combines the two

#### Scenario: Every rule set

- **WHEN** a video is checked under every rule set
- **THEN** the entries' identifiers are `wcag-2-2-sc-2-3-1`, `trace-2024`, `iso-9241-391-2016`,
  `itu-r-bt1702-3`, `ofcom-2017` and `nhk-jba-2020`, in this order, with the short names "WCAG
  2.2 SC 2.3.1", "Trace 2024 proposal", "ISO 9241-391:2016", "ITU-R BT.1702-3", "Ofcom 2017" and
  "NHK/JBA 2020"
- **AND** the Ofcom entry's edition is "issue of 18 July 2017", and the HTML report shows it next
  to the name

#### Scenario: A rule set is given twice

- **WHEN** the same rule set is given twice
- **THEN** no report is written and the error names the rule set

### Requirement: The HTML report shows the evidence of each rule set

For each rule set the HTML report SHALL show its name, analysis version and verdict; whether the
rule set is a proposal; each failure with its clause, time span, measurements against limits and
area; a timeline of failures and warnings over the video; a static chart of the transition count
over time with the count limit; the window it measured in; the interpretations relied on, each
linked to its decision record; its evidence notes; and the warnings.

#### Scenario: A failure inside a WCAG window

- **WHEN** a WCAG failure covers 22,400 pixels of a 341 x 256 window at column 800 and row 400
- **THEN** the report shows 25.7% of that window, its size and position, and the clause

#### Scenario: A failure that rests on an interpretation alone

- **WHEN** a failure rests on an interpretation alone
- **THEN** the report says it would pass under the lenient reading and names the
  interpretation

### Requirement: Each failure names the measurement that found it

In a report of a file measured as frames and as fields, every failure and every warning SHALL
name the measurement that found it, the frames or the fields: the JSON report as `found_in`, the
HTML report in a sentence under the failure. A report of a file measured once SHALL name none,
and `found_in` SHALL be null in its JSON report. A rule set SHALL fail when either measurement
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

- **GIVEN** an MPEG-2 transport stream the model admits whose 20th picture has no timestamp
- **WHEN** the command writes its reports
- **THEN** the JSON report gives the stop at 18/25 s with the model's reason
- **AND** the HTML report says the fields were measured up to 0:00.72 only

#### Scenario: An H.264 picture without a PES time

- **GIVEN** an H.264 transport stream with 19 consecutive 25 Hz frames in display order
  followed by a frame without a PES time
- **WHEN** the command checks it with one thread and with twenty threads
- **THEN** both reports count 38 fields and give the stop at 19/25 s
- **AND** both keep the failures detected in those fields

#### Scenario: A field failure after the stop

- **WHEN** a report holds a field failure whose last sample is after the time the fields stopped
- **THEN** the report is refused as inconsistent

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

### Requirement: A stated viewing condition in words

The HTML report and the summary SHALL give each stated value as the user gave it and, where it
was given in another unit than `mm` or as a diagonal, in millimetres to a tenth (ADR 0369).

#### Scenario: A width and height in centimetres

- **WHEN** the user stated a screen of `121x68cm` seen from `2.5m`
- **THEN** the HTML report reads "a screen of 121x68cm (1210×680 mm), seen from 2.5m (2500 mm), as
  you stated"

#### Scenario: A diagonal in inches

- **WHEN** the user stated a screen of `23in` seen from `71cm` for a 16:9 video
- **THEN** the summary reads "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm), as you
  stated"

### Requirement: A size shown at recorded

Under a size shown at, the JSON report's `viewing_condition` SHALL have `source` `shown_at`,
`shown_width_css_px`, `shown_height_css_px`, `pattern_nearest_viewing_distance_css_px` and
`pattern_farthest_viewing_distance_css_px`, and the HTML report SHALL name the size as stated.
Refer to ADR 0370.

#### Scenario: A full-screen viewport

- **WHEN** a user runs `seizurecheck --shown-at 2560x1440px --json - video.mp4`
- **THEN** `viewing_condition` is `{"source": "shown_at", "shown_width_css_px": 2560,
  "shown_height_css_px": 1440, "pattern_nearest_viewing_distance_css_px": 3240,
  "pattern_farthest_viewing_distance_css_px": 9720}`

### Requirement: Each failure and warning links to its fixing section

The HTML report SHALL link every failure and every warning to the section of
`docs/fixing-a-failure.md` for its kind, at the same Git reference as the other links into the
repository. The page SHALL have one section for every failure kind and every warning kind of the
JSON schema. The link's fragment SHALL be the anchor of that section's heading.

#### Scenario: A luminance flash failure

- **WHEN** the HTML report shows a failure of kind luminance flash
- **THEN** it links to `docs/fixing-a-failure.md#luminance-flashes`

#### Scenario: Every kind has a section

- **WHEN** the fixing page is checked against the failure kinds and warning kinds of the JSON
  schema
- **THEN** each kind has a section whose anchor is the one the report links to for it

#### Scenario: A warning

- **WHEN** the HTML report shows a warning of kind extended flashing
- **THEN** it links to `docs/fixing-a-failure.md#extended-flashing`

### Requirement: The WCAG verdict says its level and the criteria it does not check

The HTML report SHALL say under the WCAG rule set's verdict that Success Criterion 2.3.1 is
Level A and that 2.3.2 and 2.2.2 are not checked.

#### Scenario: A report holds the WCAG rule set

- **WHEN** the HTML report is written with the WCAG rule set
- **THEN** it says "Success Criterion 2.3.1, Level A. 2.3.2 and 2.2.2 are not checked."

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

### Requirement: Each failure names the display it was measured on

In an entry that lists another display in `also_measured_with`, every failure and every warning
SHALL name the display it was measured on: the JSON report as `measured_with`, the HTML report in
a sentence under the failure or at the end of the warning. An entry measured on one display SHALL
name none: in its JSON `also_measured_with` SHALL be empty and each `measured_with` null. Refer to
ADR 0433.

#### Scenario: A failure on each display

- **GIVEN** a rule set whose result on the stated display and whose result on the BT.1886 display
  each hold a failure
- **WHEN** the two are combined
- **THEN** the rule set fails with both failures, the stated display's first, each naming its
  display

#### Scenario: A failure without its display

- **WHEN** an entry that lists another display holds a failure that names no display, or one
  that names a display the entry does not list
- **THEN** the report is refused as inconsistent

#### Scenario: The fields of a file measured on two displays

- **WHEN** an interlaced file whose frames were measured on two displays has its fields measured
  on one of them
- **THEN** each failure of the fields names that display

#### Scenario: Fields measured on a display the frames were not measured on

- **WHEN** the fields of a rule set were measured on a display its frames do not list
- **THEN** the two results do not combine

#### Scenario: Failures in fields measured on both displays

- **WHEN** a rule set finds a failure on each display in the fields
- **THEN** the combined result names the fields and the correct display on each failure
- **AND** a failure missing its display prevents the results from combining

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

### Requirement: The lengths of an animated image

For an animated image analysed as a loop, `video.duration` SHALL be the length of its first pass,
with each frame as long as browsers show it, and `video.loop_duration` the time from the first frame
to the end of the last frame measured. Any other file SHALL have a null `video.loop_duration`. When
decoding stopped after a time range, `video.loop_duration` SHALL be null, and so SHALL
`video.duration` unless the first pass had ended. The HTML report SHALL give both. ADR 0491 records
why.

#### Scenario: A looping GIF of 3 s

- **WHEN** a user checks a looping GIF of 16 by 8 pixels and 3 s
- **THEN** `video.duration` is 3 s and `video.loop_duration` 8.6 s, where the last
  frame measured ends
- **AND** the HTML report says "16 x 8 pixels, 0:03.00 long, analysed as a loop to 0:08.60" and how
  many frames were measured

#### Scenario: A time range inside the first pass

- **WHEN** a user checks the same GIF with `--to 0.4`
- **THEN** `video.duration` and `video.loop_duration` are null

#### Scenario: A video file

- **WHEN** a user checks a MOV file
- **THEN** `video.loop_duration` is null

### Requirement: The pass of a time

Each time in the JSON report SHALL give `pass`: for a time in a loop whose first pass ended, the
number of the pass that holds it, counted from 1, and the time since that pass started as a number
and an exact fraction, otherwise null. The time at which one pass ends SHALL lie in the next. A
failure, a warning and a still frame past the first pass SHALL name the pass and the time in the file
in the HTML report.

#### Scenario: A failure in the second pass

- **WHEN** a looping GIF of 3 s fails from 3.3 s to 3.4 s
- **THEN** the failure's `start.pass` gives the number 2 and 0.3 s, and its `end.pass` the number 2
  and 0.4 s
- **AND** the HTML report's heading of the failure gives "0:03.30 (second pass, 0:00.30 of the file)"
  and "0:03.40 (second pass, 0:00.40 of the file)"

### Requirement: The frame rate the report states

The frame rate in `video` SHALL be the rate of the grid of the stream's frame slots when every
frame sits on that grid, else the rate the file states when every frame sits on that grid, else
null. A frame lost from the grid SHALL keep the rate. A step over an MP4 edit boundary that is no
whole number of frame durations SHALL leave the frames with no rate. An animated image SHALL have
no frame rate.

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

#### Scenario: A rate FFmpeg's Matroska reader approximates

- **WHEN** a user checks H.264 at 120,000/1,001 frames per second in Matroska, which FFmpeg's
  reader states as 29,011/242
- **THEN** `video.frame_rate` is 120,000/1,001

### Requirement: The frame number of a time

Each time in the JSON report SHALL give `frame`, its slot on the grid of `video.frame_rate`
counted from 0 at the first frame: the slot of the frame shown at the time, where a time up to
a quarter of a frame before a slot names that slot, and so a field names its frame. Without a frame
rate, `frame` SHALL be null. Why:
`docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.

#### Scenario: A failure in a file at 25 frames per second

- **WHEN** a user checks an MXF file at 25 frames per second whose frame flashes from 1 s on
- **THEN** the first failure's `start.frame` is the start of its time times 25

#### Scenario: A file without a constant frame rate

- **WHEN** a user checks a file whose `video.frame_rate` is null
- **THEN** every `frame` and every `timecode` in the report is null

### Requirement: The start timecode

`video.timecode` SHALL give the timecode the file states for its first frame, from the container
where it states one and else from the first frame of the video stream, with `source`, the frames
per second the timecode counts, or null when it counts in none at the frame rate, and whether it
is drop frame. It SHALL be null when the file states no timecode.

#### Scenario: An MXF file with a material package timecode

- **WHEN** a user checks an MXF file whose material package starts at 10:00:00:00 at 25 frames
  per second
- **THEN** `video.timecode` gives the start 10:00:00:00, the source `container`, 25 frames per
  second and no drop frame

#### Scenario: A transport stream with a group of pictures timecode

- **WHEN** a user checks an MPEG-2 transport stream that states 10:00:00:00 only in the group of
  pictures headers of its video
- **THEN** `video.timecode` gives the start 10:00:00:00 and the source `stream`

#### Scenario: A group of pictures header before every frame

- **WHEN** a user checks an MPEG-2 stream of field pictures with a group of pictures header
  before each frame, the first at 00:00:00:00
- **THEN** `video.timecode` gives the start 00:00:00:00, the time code of the first frame's
  group, and the source `stream`

#### Scenario: An edit list that leaves out the picture of the first group header

- **WHEN** a user checks MPEG-2 video in an MP4 file with no timecode track, whose first group
  of pictures header stands before an I picture that the file's edit list leaves out, and the
  first frame shown has no group header of its own
- **THEN** `video.timecode` is null

### Requirement: The start timecode counts on over a start left out

When the start of the video was left out, or may have been, `video.timecode` SHALL give the
container's timecode counted on by the length of the part left out. It SHALL be null when that length
is unknown or no whole number of frames.

#### Scenario: A recording whose start was left out

- **WHEN** a user checks an H.264 recording in a MOV file at 25 frames per second, whose timecode
  track starts at 10:00:00:00 and whose first 3 pictures were left out
- **THEN** `video.timecode` gives the start 10:00:00:03

#### Scenario: A recording that does not say how much was left out

- **WHEN** the same recording has an edit list that starts at the first frame analysed
- **THEN** `video.timecode` is null

### Requirement: The timecode of a time

Each time with a `frame` SHALL give `timecode`, the label the start timecode counts to after that
many frames, when the start timecode counts at the frame rate: a whole rate, or 24, 30 or 60 for
23.976, 29.97 and 59.94 frames per second. Drop frame SHALL count only at 29.97 and 59.94 and
leave out the labels each minute but every tenth starts with. Otherwise `timecode` SHALL be null.

#### Scenario: A timecode at 25 frames per second

- **WHEN** a time of a file at 25 frames per second whose start timecode is 10:00:00:00 has the
  frame 94
- **THEN** its `timecode` is 10:00:03:19

#### Scenario: Drop frame at the turn of a minute

- **WHEN** a file at 29.97 frames per second states 00:00:59;00 in drop frame for its first frame
- **THEN** frame 30 has the timecode 00:01:00;02 and frame 53 the timecode 00:01:00;25

### Requirement: Times in the HTML report

The HTML report SHALL write the start and the end of each failure and warning and the time of
each still frame as the timecode, followed by the time and the frame number in brackets, such as
"10:00:03:19 (0:03.76, frame 94)", or as the time and the frame without a timecode. A failure's
heading SHALL give how many frames it spans. The "Format" line SHALL end with the start timecode
and where the file states it.

#### Scenario: A failure in a file with a start timecode

- **WHEN** a user checks an MXF file at 25 frames per second whose start timecode is 10:00:00:00
- **THEN** the heading of the first failure gives its start as a timecode from 10:00:00:00 with
  the time and the frame in brackets, and the frames it spans

### Requirement: The cycles per degree of a stretched picture are called bounds

When a size shown at stretches the picture, the HTML report SHALL call the figures in cycles
per degree bounds. Whatever the direction of the stripes, a stripe period has at least the
figure from the nearest distance and at most the figure from the farthest. The JSON schema
SHALL describe `cycles_per_degree` as the lower bound and `cycles_per_degree_at_coarse_end` as
the upper bound for a stretched picture.

#### Scenario: Bounds on a stretched picture

- **WHEN** a report of a 1920 by 1080 video shown at 960 by 1080 CSS pixels holds a pattern
  failure whose periods are 2.83 to 5.69 cycles per degree from the nearest distance and 16.96
  to 34.14 from the farthest
- **THEN** the HTML report gives these figures and adds "The page stretches the picture, so
  these figures are bounds: the stripes have at least the first ones and at most the second,
  whatever their direction"
- **AND** shown at 1920 by 1080 CSS pixels it gives the figures without that sentence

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

### Requirement: A red flash failure describes the light at both endpoints

The HTML and JSON reports SHALL give both endpoint luminances in cd/m² for a red
flash failure with an identified pair. Otherwise they SHALL say why no pair is given.
The JSON field `red_transition` SHALL be null for every other failure.

#### Scenario: One unit above black

- **WHEN** one endpoint has a luminance of 1/65536 cd/m²
- **THEN** the JSON report gives 0.0000152587890625 cd/m² and HTML distinguishes it from zero

#### Scenario: No single pair

- **WHEN** only the gradual count fails at the start, sampled transitions disagree,
  the WCAG exemption for two small bursts just ended, an ISO count fell below the upper bound
  through expiry or a requested range may have cut off the start
- **THEN** the reports describe the limitation without giving a guessed luminance

### Requirement: Each still says which frame it shows

Each still's caption SHALL say which frame of the failure it shows: "First frame" at the failure's
start time, "Last frame" at its end time, and "Frame" for a failure whose start and end are one
time or for a still at any other time.

#### Scenario: The first and the last frame of a failure

- **WHEN** the caller passes a still at 67/30 s and one at 105/30 s for a WCAG failure from
  67/30 s to 105/30 s
- **THEN** the failure shows "First frame at 0:02.23, flash area outlined" and after it "Last
  frame at 0:03.50, flash area outlined"

#### Scenario: A failure of one frame

- **WHEN** the caller passes a still at the start of a failure that starts and ends at 67/30 s
- **THEN** the caption reads "Frame at 0:02.23, flash area outlined"

### Requirement: The stills of a failure found in the fields name their samples

For a failure found in the fields, the still of its first frame SHALL name the failure's `still`
sample and the still of its last frame its `last` sample. The report SHALL refuse a still at any
other time.

#### Scenario: The last still of a failure found in the fields

- **GIVEN** a failure found in the fields from presentation sample 67 to presentation sample 105
- **WHEN** the caller passes a still at each of the two sample times
- **THEN** the last still's caption names source picture 52, its bottom field and presentation
  sample 105
- **AND** a still at the time of sample 104 is refused

### Requirement: The marked picture

For a failure with a marked picture, the HTML report SHALL show it after the still of the first
frame. In it the pixels over the limit SHALL be white and every other pixel grey, and white SHALL
have a contrast of at least 7:1 to every grey in it. The picture SHALL NOT move.

#### Scenario: The place of the marked picture

- **WHEN** the caller passes a marked picture for a failure with two stills
- **THEN** the failure shows the first still, the marked picture and the last still in this order

#### Scenario: A bright frame

- **WHEN** a frame is white where no pixel is over the limit
- **THEN** the marked picture shows those pixels as the grey `#595959`

### Requirement: The caption of the marked picture

The caption of a marked picture SHALL say what white means, and give the time of the frame, the
number of pixels over the limit, their share of the frame and the fewest transitions each has. It
SHALL be the picture's text alternative too. When the caller gives two flash areas, that of the check and that of
the second count, the caption SHALL give both in this order, and then the number of white pixels.

#### Scenario: A luminance failure

- **WHEN** the caller passes a marked picture for a luminance failure
- **THEN** its caption names the pixels over the limit in white and counts luminance transitions

#### Scenario: Two counts that differ

- **WHEN** the caller gives 524,734 pixels of the check and 522,119 of the second count, measured on the whole
  frame of 1920 by 1080 pixels
- **THEN** the caption gives the 524,734 pixels, then the 522,119 pixels, and says how many pixels are white and that
  they are 25.1% of the frame

#### Scenario: Two counts as large that differ

- **WHEN** the caller gives two counts of 8,000 pixels each
- **THEN** the caption says that the second count found as many pixels, and that they may not all be the same

#### Scenario: More white pixels than the second count

- **WHEN** the caller gives 6,480 pixels of the second count, measured on the whole frame, and 12,312 white ones
- **THEN** the caption says that the second count found the white pixels in its two ways of counting

#### Scenario: Two counts in a window

- **WHEN** the caller gives two counts of the window that holds the most pixels
- **THEN** the caption says that both are of that window, and that the white pixels are of the whole frame

### Requirement: The reason for no marked picture

For a failure without a marked picture, the HTML report SHALL show the reason the caller passes as a
sentence. It SHALL refuse a mark for a failure that does not exist.

#### Scenario: A pattern

- **WHEN** the caller passes the reason that the failure is a pattern
- **THEN** the failure says that no pixels are marked and that seizurecheck keeps the rectangle
  around a pattern, not its pixels

#### Scenario: A mark for a failure that doesn't exist

- **WHEN** the caller passes a mark for the third failure of a rule set with two
- **THEN** no report is written and the error names the rule set and the failure

### Requirement: The report names pictures dropped inside an HEVC or VVC video

When FFmpeg dropped pictures inside an HEVC or VVC video, the JSON report SHALL give `video.dropped_pictures`
with their `count`, the number of `places`, and the times `first` and `last` of the first frame after
the first and after the last place. It SHALL be null otherwise. The HTML report SHALL say the same as
the summary under its counts. No verdict SHALL change.

#### Scenario: Two recordings joined at a broken link access picture

- **WHEN** a user checks an HEVC stream at 25 frames per second that lost 3 pictures where its tenth
  frame analysed starts a sequence
- **THEN** `video.dropped_pictures` gives 3 pictures at 1 place, first and last at 9/25 s, and the HTML
  report says under its counts that FFmpeg dropped 3 pictures at 0:00.36

### Requirement: A fail names the stricter side every failure rests on

When every failure of a rule set rests on an interpretation whose applied reading is the stricter
side of a point the text is silent on, and no flash moves beside a failure, the HTML report SHALL
name it under the verdict, in the list of verdicts and in the rule set's section, by its applied
reading with its identifier in parentheses. Any other fail, and a pass, SHALL name none. The JSON
report SHALL stay as it is. Refer to ADR 0453.

#### Scenario: Every failure rests on a stricter side

- **WHEN** every failure of an Ofcom result rests on `ofcom-pacing-follows-from-the-count`
  alone
- **THEN** the HTML report writes "Every failure rests on the stricter side seizurecheck takes
  where the text is silent: the allowance applies only when the rises and the falls are both far
  enough apart (ofcom-pacing-follows-from-the-count)." under the verdict, in the list of verdicts
  and in the rule set's section

#### Scenario: A reading that leaves out a stated rule

- **WHEN** every failure of an ITU-R BT.1702-3 result rests on
  `red-flash-by-the-iso-definition`, whose lenient reading leaves out the red rule
- **THEN** the HTML report names no stricter side

#### Scenario: One failure rests on none

- **WHEN** a rule set has a failure that rests on a stricter side and one that rests on no
  interpretation
- **THEN** the HTML report names no stricter side

### Requirement: Flashes that move beside a failure leave the verdict without a stricter side

A failure counted pixel by pixel leaves out the flashes that move during it, which can be other
flashes. When one of their changes reaches outside its bounds, the verdict SHALL name no stricter
side, in the HTML report and in the summary. Refer to ADR 0453.

#### Scenario: Another flash moves beside the failure

- **WHEN** the one failure of an Ofcom result rests on `nine-frames-are-360-ms`, and during it a
  patch elsewhere in the picture flashes faster and moves
- **THEN** neither the HTML report nor the summary names a stricter side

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

### Requirement: The report says which frame an end is

In the JSON report `end` SHALL be the last frame of a failure or a warning, which is part of it. A stretch of
a count SHALL give the first frame after it in `until`, or the end of the last frame of the video. Where a stretch
goes on at the end of a time range, `until` SHALL be that end. Both ends of a time range SHALL be part of it. The
schema SHALL say in which cases the frame at `until` can be part of the stretch.

#### Scenario: A failure in one frame

- **WHEN** a video of 30 frames fails at its frame 26 alone
- **THEN** `start` and `end` of the failure are frame 26
- **AND** the count goes from `start` 26 to `until` 27

#### Scenario: A range that ends in a failing frame

- **WHEN** the same video is checked with `--to 26f`
- **THEN** the last count starts at frame 26, and its `until` is the end of the range, which is in frame 26

#### Scenario: Flashing over the duration limit of the relaxed tier

- **WHEN** a failure of the NHK/JBA guideline is for flashing that went on for too long
- **THEN** its limit gives the time of the first transition in `first_transition` and of the last in `last_transition`

### Requirement: Every field is in every report

Every field SHALL be in every JSON report: null, or an empty list, where there is nothing to give. An object that
comes in several forms SHALL have every field of the form that its `type`, `source` or `status` names. The schema
SHALL require each one.

#### Scenario: A file measured in its frames alone

- **WHEN** a progressive file is checked
- **THEN** `presentation` is null and each failure has `found_in` with null

### Requirement: Names that a program can compare

The values of a fixed list SHALL be spelled with underscores, and identifiers of rule sets, interpretations and
entries of `not_covered` with hyphens. From version 1.0.0 on both SHALL keep their meaning in every later
release. The schema SHALL say which texts are identifiers, which are FFmpeg's names and which are for people.

#### Scenario: The field order of an interlaced file

- **WHEN** the fields of a file whose top field comes first are measured
- **THEN** `video.scan` and `presentation.source_field_order` are both `top_field_first`

### Requirement: A stated range of distances recorded

For a stated range of distances the report SHALL record the nearest distance as
`viewing_distance_mm` and the farthest as `farthest_viewing_distance_mm`, which SHALL be null for one
distance.

#### Scenario: The user stated a range of distances

- **WHEN** the user stated a screen of `509x286mm` seen from `50cm..1.5m`
- **THEN** the report records the distance `50cm..1.5m`, `viewing_distance_mm` 500 and
  `farthest_viewing_distance_mm` 1500

#### Scenario: One distance has no farthest

- **WHEN** the user stated a screen of `121x68cm` seen from `2.5m`
- **THEN** `farthest_viewing_distance_mm` is null

### Requirement: The flash map in the HTML report

For each rule set that counted transitions the HTML report SHALL show a flash map: one still image
with a white square in each cell that has transitions, larger for more transitions per pixel, over
a darkened frame of the video when the caller gives one, and a legend with the numbers of each size.
The squares SHALL keep a contrast of at least 7 to 1 on every frame.

#### Scenario: A failing rule set

- **WHEN** the report has a rule set that counted transitions
- **THEN** its section has a flash map with a legend in transitions per pixel

#### Scenario: A rule set without transitions

- **WHEN** a rule set counted no transition
- **THEN** its section has no flash map

### Requirement: The caption of a flash map

The caption of a flash map SHALL say when the frame below it is shown, how many cells have
transitions, that the map shows where flashing happened and not where the video fails, and which
flashing is not in it.

#### Scenario: The caption of a map

- **WHEN** 113 of 576 cells have transitions
- **THEN** the caption says "113 of 576 parts have some."
- **AND** it says that the map shows where flashing happened, not where the video fails
- **AND** it says that a cut to a brighter or darker scene adds transitions too
- **AND** it says that the separate counts of scene changes, moving flashes and red areas are not in it

### Requirement: The flash map in the JSON report

The JSON report SHALL give the flash map of a rule set in `flash_map`: the side of a cell in pixels,
the columns, the rows, and the luminance and the red transitions of each cell, row by row. The field
SHALL be null for a rule set that counted no transition. A map whose grid does not fit the
picture SHALL be refused.

#### Scenario: A map of luminance flashes alone

- **WHEN** a rule set counted luminance transitions and no red ones
- **THEN** `luminance_transitions` has one number for each cell
- **AND** `red_transitions` is null

#### Scenario: A grid of another picture

- **WHEN** the cells of a map cover more or less than the picture
- **THEN** no report is written and the error names the rule set

### Requirement: Maps of several measurements

Where a file was measured on several displays, or in its frames and its fields, each cell of the
report's flash map SHALL hold the largest number of any measurement.

#### Scenario: Frames and fields

- **WHEN** a cell has 5 transitions in the frames and 3 in the fields
- **THEN** the report gives 5 for it

### Requirement: The count of the interpretations

The JSON report SHALL give as `interpretation_count` how many different interpretations its verdicts
rely on, each counted once however many rule sets list it. It is the number the HTML report prints.

#### Scenario: Two rule sets that share an interpretation

- **WHEN** two rule sets list the same interpretation and each lists one more
- **THEN** `interpretation_count` is 3

### Requirement: The reports give the largest flash area within the limit

Each rule set of the JSON report SHALL list in `largest_flash_areas`, per kind of flash that has
one, the largest flash area within the area limit, with the time of its frame and the area limit.
For a rule set that does not measure it the value SHALL be null. The HTML report SHALL give each in
a sentence with the area, the limit and the time. Refer to ADR 0531
(`docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`).

#### Scenario: A pass close to the limit

- **WHEN** a white box over 23.98% of the frame flashes on black more often than the flash limit
  allows and ITU-R BT.1702-3 passes
- **THEN** its entry lists one largest flash area for luminance flashes with the share 23.98% and the
  limit 25%, and the HTML report gives the same with the time

#### Scenario: No flash

- **WHEN** a video never changes
- **THEN** ITU-R BT.1702-3 has an empty `largest_flash_areas`, WCAG 2.3.1 and the Trace Center 2024
  proposal have null, and the HTML report has no sentence about it

#### Scenario: An area over its limit

- **WHEN** an entry gives a largest flash area over its area limit or beside a failure of its kind
- **THEN** no report is written and the error names the rule set

### Requirement: The schema says what the largest flash areas leave out

The JSON Schema SHALL say that `largest_flash_areas` is null where the rule set does not measure the
area. It SHALL say that the list leaves out a kind that fails, and all luminance flashes once one used
the relaxed tier, and name the list that gives the area of the flash. It SHALL say too that this is so
where that flash broke a limit of the tier only in the margin of a time range, and that the list leaves
out red flashes that build up over several frames.

#### Scenario: A pass with an empty list

- **WHEN** a program reads an empty list of a rule set that passes without a warning, for a file
  checked without a time range
- **THEN** the schema tells it that no pixel had more transitions than the flash limit allows, and
  that red flashes that build up over several frames are not included

### Requirement: Several measurements give one largest flash area

Where a file is measured in several ways, the entry SHALL give the larger flash area, at the earlier
time where two are equal, and none for a kind that fails in any of them.

#### Scenario: Fields and frames

- **WHEN** an interlaced file has a flash area of 10% of the frame in its frames and 12% in its fields,
  both within the limit
- **THEN** its entry lists the 12%

### Requirement: A large flash within the area limit says how much of the view it covers

The JSON report SHALL give the warning kind `large_in_view` with a `solid_angle` that holds
`steradians` and `limit_steradians`, and null in `solid_angle` for any other kind. The HTML report
SHALL give the solid angle, the share of the frame and the area limit, SHALL say that it takes the
screen and the nearest distance the report assumes, and SHALL say that the verdict does not change.

#### Scenario: A box over a tenth of the frame

- **WHEN** 240 of the 2,304 pixels of a 64 by 36 video flash and no screen is stated
- **THEN** the JSON report gives 0.020577 sr against 0.006 sr
- **AND** the HTML report says "it covers 0.021 sr of the view"

### Requirement: Identifiers that go away

From version 1.0.0 on, removing or renaming the identifier of a rule set SHALL raise the major number of
`schema_version`, and so SHALL renaming another identifier while what it names stays. An interpretation, evidence note
or entry of `not_covered` that stops appearing because what it names is gone SHALL raise no number, and its identifier
SHALL NOT name anything else later. An unused fixed value SHALL stay in the schema until the major number goes up.

#### Scenario: Another reading takes the place of an old one

- **WHEN** a release reads an unclear passage in another way, and no report lists the interpretation of the old reading
- **THEN** the major number of `schema_version` stays
- **AND** the new reading has an identifier that no release used before

#### Scenario: A warning that is no longer given

- **WHEN** a release gives no warning of a certain kind any more
- **THEN** the schema still lists that kind

### Requirement: The count chart legend explains each line

The HTML report SHALL explain each line in the count chart legend. For a kind of flash with a
relaxed tier, the report SHALL NOT say that crossing the line where the tier starts is enough
to fail.

#### Scenario: A pass above the start of the relaxed tier

- **WHEN** the NHK/JBA result is a pass with a warning at 8 luminance transitions in one second
- **THEN** the legend says the relaxed tier applies above 6 luminance transitions
- **AND** the chart does not say the rule set fails above that line for luminance flashes
