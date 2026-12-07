## ADDED Requirements

### Requirement: The red rule is read under each red test apart

For content with two red tests, every reading of the red rule SHALL run once under each test,
with the flags and red shares of that test and counts of its own. In the comparison within
66 ms, the newest sample that is on the other side of that test and far enough away decides the
direction. A frame SHALL fail for red flashes when it fails under either test. This is an
interpretation, recorded in ADR 0334.

#### Scenario: A red of the own primaries against a red of BT.709 primaries only

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries at 25 frames
  per second changes at each of the frames 2 to 8 between (600, 300, 300), a saturated red in
  its own primaries, and (544, 457, 311), whose red share is 0.7030 in its own primaries and
  0.8288 in BT.709 primaries, 0.20000012 apart
- **THEN** each change is a red transition under the own test and none under the BT.709 test,
  and every rule set fails for red flashes only

#### Scenario: Four runs under each test

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries at 25 frames
  per second shows, for three frames each, (544, 457, 311), (600, 300, 300), (544, 457, 311),
  (600, 300, 300), (544, 457, 311), the blue (64, 64, 748), (544, 457, 311), the blue and
  (544, 457, 311), all within 1 cd/m2 of each other
- **THEN** the own test counts four runs and the BT.709 test four, every rule set passes, and
  the largest count of red transitions in each result is four

#### Scenario: A fall under the own test and a rise under the BT.709 test

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries at 30 frames per second shows (400, 64, 64) for
  four frames, (400, 64, 355) for one and (400, 343, 64) for one, again and again, where the
  third colour is a saturated red in BT.709 primaries only, 0.2605 from the first and 0.2089
  from the second, and the second is 0.1885 from the first
- **THEN** the third colour falls from the first under the own test, the first rises from the
  third, and every rule set fails for red flashes

#### Scenario: A transition of the BT.709 test before a burst of the own test

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries at 30 frames per second shows the blue
  (64, 64, 748) for five frames, (544, 457, 311) for one, which is a saturated red in BT.709
  primaries only, then (600, 300, 300) and the blue in turn with changes at frames 6, 11, 16, 21,
  26, 31 and 35
- **THEN** the seven changes are seven runs under the own test, 29 frames from the first to the
  last, and every rule set fails for red flashes
- **AND** with the last change at frame 36, a second after the first, every rule set passes

#### Scenario: A gradual flash that only the own share turns at

- **WHEN** 8-bit Display P3 content at 120 frames per second shows (70, 0, 33) for one frame,
  (70, 34, 0) for nine, (35, 27, 0) for one and (70, 34, 0) for nine, again and again, with red
  shares of 0.8011, 0.7929 and 0.6053 in its own primaries and of 0.8530, 0.8599 and 0.6556 in
  BT.709 primaries, the first colour 0.2170 from the third and the second 0.0899
- **THEN** the rule sets that count between turning points of the red share fail for red flashes
- **AND** the Trace Center 2024 proposal passes

#### Scenario: Two reds of BT.709 primaries only

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries at 25 frames
  per second changes at each of the frames 2 to 8 between (514, 447, 64) and (573, 64, 501),
  which are saturated reds in BT.709 primaries only and 0.2047 apart
- **THEN** every rule set passes

### Requirement: The second red test adds red findings alone

The second red test SHALL add no finding but red flashes. Luminance flashes, warnings, scene
changes and patterns SHALL be those of the own test's reading of the content. On content with
two red tests the count timelines of a result SHALL come in the order luminance, red, scene
changes, and on other content their order SHALL stay that of ADR 0325. This is recorded in
ADR 0334.

#### Scenario: Greys in any primaries

- **WHEN** a full frame of 8-bit sRGB-coded greys at 15 frames per second shows the codes 0, 69,
  97, 69, 118, 0, 0, 108, 108, 0, 0, 108, 108, 0, 0, 108, 108, 108, 0, 97, 85, 0 and 149, read in
  625-line BT.601, Display P3, cinema-white P3 or BT.2020 primaries
- **THEN** every rule set has the verdict, the failures, the warnings and the counts it has on
  the same greys in BT.709 primaries

#### Scenario: A red count of the BT.709 test under the NHK/JBA guideline

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries cuts once from
  black to (544, 457, 311), a saturated red in BT.709 primaries only
- **THEN** the count timelines of the NHK/JBA guideline come luminance, red, scene changes

#### Scenario: The count order of a BT.709 video

- **WHEN** a full frame of 8-bit sRGB content at 25 frames per second shows the greys 0, 65, 90,
  91 and 92 from frames 0, 5, 10, 25 and 40 and (255, 0, 0) from frame 45, and ITU-R BT.1702-3
  reports the video from 1.8 s on
- **THEN** its count timelines come red, then luminance, the order the two readings of
  luminance transitions give them

### Requirement: A red failure of both red tests is one failure

A red failure that both red tests find SHALL be one span that holds the frames of both, with the
larger of the two flash areas and the rectangle around both. Where the two areas are equal, it
SHALL name the first window in row order. Under the Trace Center 2024 proposal its focus SHALL
be that of the test whose failure begins first and, where both begin at one frame, the focus
that holds more pixels over the limit, then the first in row order. This is recorded in ADR 0334.

#### Scenario: A Trace focus where both tests begin at one frame

- **WHEN** on a 192 by 108 frame of 10-bit narrow-range PQ content in BT.2020 primaries at 30
  frames per second, 441 pixels in columns 10 through 30 and rows 10 through 30 change between
  (544, 457, 311) and (600, 300, 300), which the own test alone counts, and 484 pixels in
  columns 130 through 151 and rows 60 through 81 between (64, 64, 748) and (544, 457, 311),
  which the BT.709 test alone counts, both at each of the frames 2 to 8
- **THEN** the Trace Center 2024 proposal has one red failure from frame 8 with an area of 484
  pixels, and its focus starts at column 111, row 41
- **AND** with the first block changing at each of the frames 1 to 7, the failure begins at
  frame 7 and its focus starts at column 0, row 0

#### Scenario: Two windows with the same area under WCAG

- **WHEN** on such a frame two blocks of 20 by 15 pixels in rows 30 through 44 change at each of
  the frames 2 to 8, the one from column 130 between (544, 457, 311) and (600, 300, 300) and the
  one from column 10 between (64, 64, 748) and (544, 457, 311)
- **THEN** WCAG 2.3.1 has one red failure with an area of 300 pixels that names the window of
  columns 0 to 33 and rows 20 to 44

### Requirement: A failure of the BT.709 test alone rests on that reading

The analysis core SHALL evaluate the red share in the content's own primaries alone as the
lenient reading of `red-share-in-bt709-primaries`: a red failure rests on it when no frame of
the failure fails under the own test. This is recorded in ADR 0165 and ADR 0334.

#### Scenario: A Display P3 red of BT.709 primaries only

- **WHEN** the whole frame of 8-bit Display P3 content at 25 frames per second changes at each
  of the frames 2 to 8 between black and (140, 60, 60), a saturated red in BT.709 primaries only
- **THEN** every red failure of every rule set rests on `red-share-in-bt709-primaries`, and
  every verdict under the lenient readings is a pass

#### Scenario: A Display P3 red of its own primaries

- **WHEN** the same content changes between black and (150, 20, 20), a saturated red in its own
  primaries too
- **THEN** no red failure rests on `red-share-in-bt709-primaries`

### Requirement: A result says when it read the red share in BT.709 primaries too

A result on content with two red tests, which is content in 625-line BT.601, Display P3,
cinema-white P3 and BT.2020 primaries, SHALL list the interpretation
`red-share-in-bt709-primaries` beside `red-on-linear-light-counted-apart`. A result on content in
BT.709 or 525-line BT.601 primaries SHALL NOT list it, although each rule set's own list of
interpretations holds it for every content. This is recorded in ADR 0334.

#### Scenario: BT.709 content

- **WHEN** 8-bit sRGB content in BT.709 primaries is analysed under any rule set
- **THEN** the result lists `red-on-linear-light-counted-apart` and not
  `red-share-in-bt709-primaries`

#### Scenario: BT.2020 content

- **WHEN** 10-bit PQ content in BT.2020 primaries is analysed under any rule set
- **THEN** the result lists both

## MODIFIED Requirements

### Requirement: Rule sets with equal limits share their work

The core MUST share photometry by model and detection by model, threshold, transition reading
and, for red transitions, red test (ADR 0334). Counting stages with equal limits and admission share their work (ADRs 0054 and 0123).
The two counts of synchronized red excursions also depend on the admission, the area limit as a
share of the frame and the merge interval (ADRs 0280, 0291 and 0325).
Relaxed tiers and scene changes have individual state.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content in BT.709 primaries at 30 frames per second is analysed against ITU-R
  BT.1702-3, Ofcom and ISO 9241-391
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, one of each under each reading, and three detection stages and five counting
  stages for red transitions

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video in BT.709 primaries at 30 frames per second is analysed against ITU-R
  BT.1702-3, Ofcom and ISO 9241-391
- **THEN** two photometry stages run, four detection stages and four counting stages for luminance
  transitions, two of each under each reading, and six detection stages and eight counting stages
  for red transitions

#### Scenario: sRGB content under five rule sets

- **WHEN** sRGB content in BT.709 primaries at 30 frames per second is analysed against the five
  rule sets other than the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses three detection and four counting stages.
  Red uses four detection and nine counting stages.

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video in BT.709 primaries at 30 frames per second is analysed against the five
  rule sets other than the NHK/JBA guideline
- **THEN** two photometry stages run. Luminance uses five detection and six counting stages.
  Red uses seven detection and twelve counting stages.

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content in BT.2020 primaries at 30 frames per second is analysed against
  the five rule sets other than the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses four detection and four counting stages:
  ITU-R BT.1702-3, Ofcom and ISO 9241-391 have one critical difference for HDR content and share
  one of each under each reading, and WCAG 2.3.1 and the Trace Center 2024 proposal have one of
  each. Red uses eight detection and, at the start, eighteen counting stages: the four and nine
  of content in BT.709 primaries once under each red test.

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on SDR content

- **WHEN** sRGB content or SDR video in BT.709 primaries is analysed against ITU-R BT.1702-3 and
  the NHK/JBA guideline
- **THEN** one photometry stage runs, four detection stages and four counting stages for
  luminance transitions, NHK/JBA scene changes reading its detection within 66 ms, and three
  detection stages and three counting stages for red transitions

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on HDR content

- **WHEN** PQ or HLG content in BT.2020 primaries is analysed against ITU-R BT.1702-3 and the
  NHK/JBA guideline, in either order, and a pixel of the first frame goes above 200 cd/m2
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, one of each under each reading, because the two have the same critical difference
  for HDR content and the same transition limit, and NHK/JBA scene changes read the detection
  within 66 ms; and six detection stages and six counting stages for red transitions, three of
  each under each red test
- **AND** until a pixel goes above 200 cd/m2, the NHK/JBA guideline adds two detection stages and
  two counting stages for luminance transitions with its numbers for SDR content

#### Scenario: The NHK/JBA guideline next to the five others

- **WHEN** content at 30 frames per second is analysed against all six rule sets
- **THEN** on sRGB content and SDR video the NHK/JBA guideline adds two detection stages and two
  counting stages for luminance transitions to the stages of the five others, and on any content
  no stage for photometry or for red transitions
- **AND** on PQ and HLG content, once a pixel went above 200 cd/m2, it adds no detection stage
  and two counting stages for luminance transitions: ISO 9241-391, which merges fast flashes,
  counts through the stage of ITU-R BT.1702-3 and Ofcom only while that stage has the same
  rings, and with the NHK/JBA guideline that stage has rings of eleven places as well

### Requirement: A stage with a merge interval counts through one without until frames come close

A counting stage with a merge interval and an admission rule that decides each frame as it
arrives SHALL count through the stage that is the same without a merge interval, until the first
frame that has an earlier frame within its merge interval, and on its own from that frame on.
This is recorded in ADR 0123. The counts of gradual red changes count apart from the first frame.

#### Scenario: Frames within the merge interval of ISO 9241-391

- **WHEN** sRGB content in BT.709 primaries is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391, and a frame comes 15 ms after the frame before
- **THEN** from that frame on, four counting stages run for luminance transitions, two under each
  reading, and two for sampled red transitions beside the four counts of gradual red changes
- **AND** each of the three rule sets gets the result it gets when analysed alone

#### Scenario: Frames just outside the merge interval of ISO 9241-391

- **WHEN** sRGB content in BT.709 primaries is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391, with frames 16 ms apart
- **THEN** two counting stages run for luminance transitions, one under each reading, and one for
  sampled red transitions
  beside the four counts of gradual red changes

### Requirement: A red transition is a change between a saturated red and a far colour

A pixel SHALL have a red transition at a frame when its code values differ from the frame before,
exactly one of its colours at that frame and at an earlier sample is a saturated red under one
red test, and the two are as far apart on the CIE 1976 u'v' diagram as the rule set's chromaticity
distance asks. The earlier samples SHALL be those of a luminance transition. The newest such
sample decides the direction. This is an interpretation, recorded in ADR 0048, ADR 0071, ADR 0194
and ADR 0334.

#### Scenario: A red share just above 0.8

- **WHEN** a frame of 8-bit sRGB content in BT.709 primaries flashes between (205, 78, 78), which
  has a red share of 0.8003, and (25, 134, 134), which is 0.2058 away and as bright
- **THEN** each change is a red transition and none is a luminance transition

#### Scenario: A red share just below 0.8

- **WHEN** the frame flashes between (204, 78, 78), which has a red share of 0.7985, and
  (25, 134, 134), which is 0.2050 away
- **THEN** no change is a red transition

#### Scenario: A red share of exactly 0.8

- **WHEN** a frame of 16-bit sRGB content flashes between (6,478, 1,042, 1,042), whose red light
  is exactly four times the light of the other two components together, and (0, 2,000, 2,000)
- **THEN** each change is a red transition
- **AND** with (6,477, 1,042, 1,042), a red share of 0.79996, none is

#### Scenario: A red two frames back at 60 frames per second

- **WHEN** a video at 60 frames per second repeats the red primary, (204, 78, 78),
  (25, 134, 134) and (204, 78, 78), where the second colour is 0.1115 from the red primary and
  no saturated red
- **THEN** the frame with (25, 134, 134) has a red transition
- **AND** with three frames of (204, 78, 78) on each side of it, it has one too, because it comes
  50 ms after the first frame that shows a change from the red primary
- **AND** with four frames of (204, 78, 78) on each side of it, it has none, because it comes
  66.7 ms after that frame

#### Scenario: A red change over two frames at 30 frames per second

- **WHEN** a video at 30 frames per second repeats the red primary, (204, 78, 78),
  (25, 134, 134) and (204, 78, 78)
- **THEN** the frame with (25, 134, 134) has a red transition, because it comes 33.3 ms after the
  first frame that shows a change from the red primary
- **AND** with two frames of (204, 78, 78) on each side of it, it has none, because it comes
  66.7 ms after that frame

#### Scenario: Red chroma in 4:2:0 video

- **WHEN** the two upper chroma samples of a four by four frame of 4:2:0 BT.709 video change
  seven times within one second between grey and a red, with a luma of 60 under the left sample
  and of 180 under the right one, where the colour is a saturated red only with the luma of 60
- **THEN** exactly the four pixels under the left sample have red transitions, a quarter of the
  frame, and the rule sets that measure the whole frame pass
- **AND** with a luma of 60 at one pixel under the right sample, five pixels have them and those
  rule sets fail with a red flash area of 5 pixels

#### Scenario: A red that holds after a change

- **WHEN** an area changes from grey 127 to the red primary at one frame of a video at 60 frames
  per second and stays red, and a second area changes two frames later, 33.3 ms
- **THEN** the first area has no red transition in the frame in which the second one changes,
  and the two are not in step under the Trace Center 2024 proposal

#### Scenario: The same light in BT.709 and in BT.2020 primaries

- **WHEN** the whole frame of 10-bit narrow-range BT.709 content at 25 frames per second changes
  at each of the frames 2 to 8 between (940, 315, 315) and the green (64, 631, 64), and that of
  BT.2020 content with the BT.709 transfer function between (794, 421, 345) and (421, 612, 270),
  the same two lights
- **THEN** every rule set fails both for red flashes

### Requirement: A red flash of HDR content is measured on its linear light as one of SDR content

For PQ and HLG content, under every rule set, the red share and the chromaticity of a red
transition SHALL come from the linear light of the content, as for SDR content: the chromaticity
in the content's own primaries, and the red share under each red test that the primaries of
the content have, two for BT.2020 primaries. Under HLG that is the scene light, before the
system gamma. This is an interpretation, recorded in ADR 0048, ADR 0090 and ADR 0334.

#### Scenario: PQ in BT.2020 primaries, both sides of a distance of 0.2

- **WHEN** 10-bit PQ content flashes between the saturated red (600, 300, 300) and (544, 457,
  311), 0.20000012 away on the u'v' diagram, within 8 cd/m2 of the red
- **THEN** every rule set fails for red flashes only, and with (552, 466, 211), 0.19999989 away,
  every rule set passes

#### Scenario: The same code values in BT.709 primaries

- **WHEN** a video flashing between (600, 300, 300) and (554, 468, 184) is tagged with BT.709 primaries, where the two colours are 0.149 apart
- **THEN** no rule set has a failure

#### Scenario: HLG red against a grey of the same luminance

- **WHEN** 10-bit HLG content flashes between the saturated red (800, 400, 400), 100.44 cd/m2,
  and grey 616, 100.29 cd/m2
- **THEN** every rule set fails for red flashes only

#### Scenario: PQ red against black, both sides of a BT.709 share of 0.8

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries at 25 frames
  per second changes at each of the frames 2 to 8 between black and (341, 250, 250), whose red
  share is 0.8014 in BT.709 primaries and 0.6754 in its own
- **THEN** every rule set fails for red flashes only, and with (340, 250, 250), a share of
  0.7980, every rule set passes

## RENAMED Requirements

- FROM: `### Requirement: A red flash of HDR content is measured in the content's own primaries`
- TO: `### Requirement: A red flash of HDR content is measured on its linear light as one of SDR content`
