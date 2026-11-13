# flash-analysis Specification

## Purpose
How the analysis core turns the frames of one video into a verdict per rule set for luminance
flashes and red flashes: transition detection, counting, the flash area, failures, and the input
it refuses. The limits themselves belong to the capability of each standard.

## Requirements

### Requirement: One pass gives a result per selected rule set

The analysis core SHALL take the frames of one video in presentation order and return one result
per selected rule set, in the order the rule sets were selected. A result SHALL hold the rule set
with its analysis version and provisional flag, the verdict, the failures and the interpretations
the verdict relied on. The verdict SHALL be a fail exactly when the result has a failure.

#### Scenario: Results in the order of selection

- **WHEN** a video is analysed against ISO 9241-391 and ITU-R BT.1702-3, selected in that order
- **THEN** the analysis returns the result of ISO 9241-391 first and the one of ITU-R BT.1702-3
  second

#### Scenario: A still video

- **WHEN** every frame of a video shows the same picture
- **THEN** every selected rule set passes with no failure

### Requirement: A rule set gets the same result alone and together with others

A rule set SHALL get the same result when it is selected alone as when it is selected together
with other rule sets that share work with it.

#### Scenario: Three rule sets in one pass

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391 together
- **THEN** each of the three results equals the result of analysing the video against that rule
  set alone

### Requirement: Rule sets with equal limits share their work

The analysis core SHALL measure luminance and the saturated-red flag once per photometric model.
It SHALL find luminance transitions once per photometric model, critical difference and
lookback, and red transitions once per photometric model, chromaticity distance and lookback.
It SHALL count once per such detection, transition limit, merge interval and admission rule.
This is recorded in ADR 0054.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** one photometry stage runs, and per kind of flash one detection stage and two counting
  stages

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** two photometry stages run, and per kind of flash two detection stages and three
  counting stages

### Requirement: A transition reaches the critical difference within 66 ms

A pixel SHALL have a luminance transition at a frame when its luminance is a new high or low that
differs from an earlier sample by at least the rule set's critical difference, the earlier sample
is at most 66 ms old, and no sample between the two lies on the other side of the current one.
This is an interpretation, recorded in ADR 0043.

#### Scenario: A rise within 66 ms at 60 frames per second

- **WHEN** a pixel rises by the critical difference over three frames at 60 frames per second,
  50 ms
- **THEN** the third of those frames has a rising transition

#### Scenario: A rise that takes longer than 66 ms at 60 frames per second

- **WHEN** a pixel rises by the critical difference over four frames at 60 frames per second,
  66.7 ms, and no part of the rise reaches it within three
- **THEN** no frame has a transition

#### Scenario: A rise that takes exactly 66 ms

- **WHEN** a pixel rises by the critical difference over two frames that are 33 ms and 66 ms
  after the start of the rise, and by less in each of them
- **THEN** the second of those frames has a rising transition
- **AND** with the second frame 67 ms after the start, it has none

#### Scenario: Seven frames at 120 frames per second

- **WHEN** a pixel rises by the critical difference over seven frames at 120 frames per second,
  58.3 ms
- **THEN** the seventh of those frames has a rising transition
- **AND** a rise that needs eight frames, 66.7 ms, has none

#### Scenario: A small dip inside a rise

- **WHEN** a pixel rises, dips by less than the critical difference and rises further
- **THEN** the dip does not hide the rise, and the pixel has one run

### Requirement: The frame before is always compared

The frame before SHALL be inside the lookback of a frame also when it is more than 66 ms old. No
frame before that one is added. A verdict SHALL list this interpretation only when two consecutive
frames of the video were more than 66 ms apart. This is an interpretation, recorded in ADR 0064.

#### Scenario: Black and white frames at 10 frames per second

- **WHEN** a video at 10 frames per second changes between black and white seven times within
  one second
- **THEN** every change is a transition and the three rule sets fail

#### Scenario: A rise over two frames at 10 frames per second

- **WHEN** a pixel at 10 frames per second rises by the critical difference over two frames,
  200 ms, and by less in each of them
- **THEN** no frame has a transition

#### Scenario: A change after a still picture of two seconds

- **WHEN** a video shows one picture for two seconds and then changes between black and white
  seven times, 100 ms apart
- **THEN** the change that ends the still picture is the first of seven transitions within one
  second, and the three rule sets fail

### Requirement: Runs are counted in a half-open second

Consecutive transitions of a pixel in the same direction SHALL form one run, which counts once, at
the frame of its first transition. A pixel exceeds a transition limit at a frame when more runs
than the limit started less than one second before that frame's time or at it. Times SHALL be
compared as exact rational numbers. This is an interpretation, recorded in ADR 0044.

#### Scenario: Seven runs spanning exactly one second

- **WHEN** the first and the seventh run of a pixel start exactly 1 s apart, at 24, 25, 30, 50 or
  60 frames per second
- **THEN** the pixel does not exceed a limit of six

#### Scenario: Seven runs spanning one frame less than a second

- **WHEN** the first and the seventh run of a pixel start one frame less than 1 s apart
- **THEN** the pixel exceeds a limit of six

#### Scenario: Thirty frames at 30,000/1,001 frames per second

- **WHEN** the first and the seventh run of a pixel start 30 frames apart at 30,000/1,001 frames
  per second, 1.001 s
- **THEN** the pixel does not exceed a limit of six
- **AND** with 29 frames, 0.9676 s, it does

### Requirement: The flash area is a pixel count on the whole frame

At every frame, the flash area SHALL be the pixels that each exceed the transition limit, counted
on the whole frame with no border trimmed. Pixels need not flash in step to add up, and the
transitions of different pixels never add up to one count. This is an interpretation, recorded in
ADR 0045 and ADR 0036.

#### Scenario: Two areas out of step

- **WHEN** two areas that each cover less than a rule set's area limit flash out of step, each
  pixel with seven runs within one second, and together they cover more than the limit
- **THEN** the rule set fails

#### Scenario: Different pixels do not share a count

- **WHEN** two areas each have four runs within one second at different times
- **THEN** no pixel exceeds a limit of six and the rule set passes

### Requirement: A failure is an unbroken span of frames

A failure SHALL cover one unbroken span of frames at which the flash area is larger than the rule
set's area limit. It SHALL hold the kind of flash, the clause, the position and timestamp of its
first and last frame, the transition limit plus one, the largest flash area of the span in
pixels, the pixel count of the frame, and the smallest rectangle around the flash area of the
span. This is recorded in ADR 0066.

#### Scenario: One stretch of flashing

- **WHEN** 8 of the 30 pixels of a 6 by 5 frame, the top row and the first two pixels of the
  second row, change between black and white at each of the frames 2 to 8 of a video at 30 frames
  per second
- **THEN** each rule set has one failure from frame 8 to frame 31
- **AND** it reports 7 transitions, an area of 8 of 30 pixels, and the bounds of columns 0 to 5
  and rows 0 to 1

#### Scenario: Flashing that stops and starts again

- **WHEN** the same flashing happens again 100 frames later
- **THEN** a rule set has two failures, from frame 8 to 31 and from frame 108 to 131

### Requirement: Input the analysis refuses

The analysis core SHALL refuse content without a photometric model, such as PQ and HLG, with an
error that names the transfer function, when the analysis is set up. It SHALL refuse a frame
whose format differs from the format the analysis was set up with, whose time base differs from
the first frame's, or whose timestamp is not after the one before, and a refused frame SHALL
change nothing. A video without frames SHALL get no verdict.

#### Scenario: PQ content

- **WHEN** an analysis is set up for content with the PQ transfer function
- **THEN** it is refused with an error that names PQ

#### Scenario: A timestamp that does not rise

- **WHEN** a frame has the timestamp of the frame before
- **THEN** the frame is refused, and the analysis goes on with the next valid frame

#### Scenario: No frames

- **WHEN** an analysis ends before any frame was given
- **THEN** it returns an error and no verdict

### Requirement: Results are identical on every platform

Every comparison that decides a verdict SHALL use integers: luminance in units of 1/65,536 cd/m2,
chromaticity in units of 1/65,536 on the CIE 1976 u'v' diagram, areas in pixels, time as products
of timestamps and the time base. A test SHALL pin, per rule set, a SHA3-256 digest of the
verdicts, failures and interpretations on the 138 Trace Center test videos for the broadcast
standards, next to the rule set's analysis version. This is recorded in ADR 0053 and ADR 0032.

#### Scenario: A result changes

- **WHEN** a change alters any verdict, failure or interpretation on those videos
- **THEN** the digest test fails until the analysis version of the rule set is raised and the new
  digest is pinned with it

### Requirement: A red transition is a change between a saturated red and a far colour

A pixel SHALL have a red transition at a frame when exactly one of its colours at that frame and
at an earlier sample inside the lookback is a saturated red, and the two are further apart on
the CIE 1976 u'v' diagram than the rule set's chromaticity distance. The lookback SHALL be the
one of luminance transitions. The newest such sample decides the direction, into red or out of
red. This is an interpretation, recorded in ADR 0048.

#### Scenario: A red share just above 0.8

- **WHEN** a frame of 8-bit sRGB content flashes between (205, 78, 78), which has a red share of
  0.8003, and (25, 134, 134), which is 0.2058 away and as bright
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
- **THEN** the frame with (25, 134, 134) has a red transition, because the red primary is 33.3 ms
  back
- **AND** the same frames at 30 frames per second have none, because the red primary is 66.7 ms
  back

#### Scenario: Red chroma in 4:2:0 video

- **WHEN** the two upper chroma samples of a four by four frame of 4:2:0 BT.709 video change
  seven times within one second between grey and a red, with a luma of 60 under the left sample
  and of 180 under the right one, where the colour is a saturated red only with the luma of 60
- **THEN** exactly the four pixels under the left sample have red transitions, a quarter of the
  frame, and the rule sets pass
- **AND** with a luma of 60 at one pixel under the right sample, five pixels have them and the
  rule sets fail with a red flash area of 5 pixels

### Requirement: Black is far from every colour

A colour without any light has no place on the CIE 1976 u'v' diagram and SHALL be further from
every colour than any chromaticity distance, so that a change between a saturated red and black
is a red transition. The darkest colour that has light SHALL be measured on the diagram. This is
an interpretation, recorded in ADR 0048.

#### Scenario: A weak saturated red against black

- **WHEN** a frame of 8-bit sRGB content flashes between (139, 50, 50), a saturated red of
  16.00 cd/m2, and black
- **THEN** each change is a red transition and none is a luminance transition

#### Scenario: The same red against the darkest grey

- **WHEN** the frame flashes between (139, 50, 50) and (1, 1, 1), which has the chromaticity of
  white, 0.1487 away
- **THEN** no change is a red transition

### Requirement: A result says when it counted red against black

A result SHALL list the interpretation `red-against-black-counts` exactly when at least one
pixel of the video had a red transition against a colour without light, whether or not the
verdict depends on those transitions. This is recorded in ADR 0069.

#### Scenario: A red flash against black

- **WHEN** a frame flashes between (139, 50, 50) and black
- **THEN** the result lists `red-against-black-counts`

#### Scenario: A red flash that never meets black

- **WHEN** a frame flashes between the red primary and grey 127
- **THEN** the result does not list `red-against-black-counts`

### Requirement: Chromaticity distances are compared as squared integers

The distance between two colours SHALL be compared with a rule set's chromaticity distance as a
squared distance in square units of 1/65,536, by cross-multiplication in integers. For a
distance of 0.2 the limit is 2^32 / 25 = 171,798,691.84 square units, which no two points have,
so "more than 0.2" and "0.2 or more" select the same pairs of colours. This is recorded in
ADR 0068.

#### Scenario: The nearest squared distances on both sides of 0.2

- **WHEN** two colours are 171,798,692 square units apart
- **THEN** they are more than 0.2 apart
- **AND** two colours that are 171,798,688 square units apart are not, and no squared distance
  between the two is a sum of two squares

#### Scenario: A limit that two points can be apart by

- **WHEN** two colours are exactly 16,384 units apart, 0.25
- **THEN** they are far enough under a distance of "0.25 or more" and not under "more than 0.25"

### Requirement: Red flashes are counted apart from luminance flashes

Red transitions and luminance transitions SHALL each form their own runs and be counted on their
own, against the same transition limit, in the same half-open second, with the same merge
interval and the same area limit. The transitions of the two kinds SHALL never add up to one
count. This is an interpretation, recorded in ADR 0048.

#### Scenario: A red flash without a luminance change

- **WHEN** a frame flashes seven times within one second between grey 127, 42.45 cd/m2, and the
  red primary, 42.52 cd/m2
- **THEN** every rule set fails with red flash failures only

#### Scenario: A luminance flash without red

- **WHEN** a frame flashes seven times within one second between black and white
- **THEN** every rule set fails with luminance flash failures only

#### Scenario: Both at once

- **WHEN** a frame flashes seven times within one second between black and the red primary, or
  between white and the red primary
- **THEN** every rule set fails with a luminance flash failure and a red flash failure

#### Scenario: Three flashes of each kind within one second

- **WHEN** a grey frame has three flashes to white and three flashes to the red primary within
  one second
- **THEN** every rule set passes, with six transitions of each kind
- **AND** a fourth flash to red fails for red alone, and a fourth flash to white for luminance
  alone

#### Scenario: Transitions in one direction only

- **WHEN** a pixel repeats (25, 134, 134), the red primary and (204, 78, 78), so that every
  change into red is a red transition and no change out of red is one
- **THEN** the transitions form one run and the rule sets pass

### Requirement: Failures of both kinds are listed in the order they began

A failure SHALL name its kind, luminance flash or red flash, and the clause of that kind. A
result SHALL list the failures of both kinds in the order of their first frames, and a luminance
flash before a red flash that begins at the same frame.

#### Scenario: Failures of both kinds in one video

- **WHEN** a video has a luminance flash failure from frame 8, a red flash failure from frame 48,
  and failures of both kinds from frame 88
- **THEN** the result lists them in that order, with the luminance flash failure of frame 88
  before the red one

#### Scenario: What a red failure holds

- **WHEN** 8 of the 30 pixels of a 6 by 5 frame change between grey 127 and the red primary at
  each of the frames 2 to 8 of a video at 30 frames per second
- **THEN** each rule set has one red flash failure from frame 8 to frame 31, with the clause of
  its red rule, 7 transitions and an area of 8 of 30 pixels

### Requirement: A rule set says what its red rule rests on

Every rule set SHALL carry, with its red flash rule, a note with the id
`red-distance-has-thin-evidence`, one sentence for a report and the path of the decision record,
which says that the chromaticity distance of 0.2 rests on thin evidence. This is recorded in
ADR 0016 and ADR 0069.

#### Scenario: The note of a rule set

- **WHEN** a caller reads the red flash rule of ITU-R BT.1702-3, Ofcom or ISO 9241-391
- **THEN** it finds the note, whose sentence names 0.2 and thin evidence and whose record is
  ADR 0016
