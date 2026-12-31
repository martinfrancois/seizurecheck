# flash-analysis Specification

## Purpose
How the analysis core turns the frames of one video into a verdict per rule set for luminance
flashes, red flashes and scene changes: transition detection, counting, the flash area, a relaxed
tier, failures and warnings, and the input it refuses. The limits themselves belong to the
capability of each standard.

## Requirements

### Requirement: One pass gives a result per selected rule set

The analysis core SHALL take the frames of one video in presentation order and return one result per
selected rule set, in selection order. A result SHALL hold the rule set with its analysis version,
the verdict, the failures, the warnings, any pattern result, the photometric model, the
interpretations relied on and any window. A verdict SHALL fail exactly when it has a failure or
pattern failure. The analysis SHALL also return its viewing condition and colour description.

#### Scenario: Results in the order of selection

- **WHEN** a video is analysed against ISO 9241-391 and ITU-R BT.1702-3, selected in that order
- **THEN** the analysis returns the result of ISO 9241-391 first and the one of ITU-R BT.1702-3
  second

#### Scenario: A still video

- **WHEN** every frame of a video shows the same picture without a regular pattern
- **THEN** every selected rule set passes with no failure and no warning

#### Scenario: A stationary pattern

- **WHEN** every frame of a video shows still upright stripes with a period of 20 pixels over
  the whole frame for 16 frames at 30 frames per second
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail with a
  stationary pattern failure and no flash failure, and WCAG 2.3.1 and the Trace Center 2024
  proposal pass

#### Scenario: A rule set with a window

- **WHEN** a 1920 by 1080 video is analysed against WCAG 2.3.1 under the default viewing
  condition
- **THEN** the result names a window of 341 by 256 pixels

#### Scenario: The photometric model of each verdict

- **WHEN** SDR video is analysed against all six rule sets
- **THEN** the results of ITU-R BT.1702-3, WCAG 2.3.1, the Trace Center 2024 proposal and the
  NHK/JBA guideline name the BT.1886 model, and those of Ofcom and ISO 9241-391 the Ofcom table
  model

#### Scenario: PQ content without colour tags

- **WHEN** a decoder hands over PQ content without tags as SDR video in BT.709 primaries, and the
  10-bit greys 572 and 590 flash, which are 201.49 and 245.06 cd/m2 under PQ
- **THEN** each of the five rule sets other than the NHK/JBA guideline passes, because on a
  BT.1886 display the two are 54.09 and 58.80 cd/m2
- **AND** the analysis names the colour description of SDR video and each result the BT.1886 or
  the Ofcom table model, where the same frames tagged as PQ fail each of the five

### Requirement: A rule set gets the same result alone and together with others

A rule set SHALL get the same result when it is selected alone as when it is selected together
with other rule sets that share work with it. The result SHALL also be the same across
thread counts.

#### Scenario: Three rule sets in one pass

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391 together
- **THEN** each of the three results equals the result of analysing the video against that rule
  set alone

#### Scenario: Five rule sets in one pass

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391 and the
  Trace Center 2024 proposal together
- **THEN** each of the five results equals the result of analysing the video against that rule
  set alone

#### Scenario: The NHK/JBA guideline with the five others

- **WHEN** a video is analysed against all six rule sets together
- **THEN** each of the six results equals the result of analysing the video against that rule
  set alone

#### Scenario: The first change counts for one rule set only

- **WHEN** the first change of a video is the first frame with a colour, a dark red that is a
  transition under ITU-R BT.1702-3 and none under Ofcom, and flashes follow
- **THEN** the Ofcom result equals the result of analysing the video against Ofcom alone, in
  batches and one frame at a time

#### Scenario: A second holds fewer than nine frames

- **WHEN** half of the picture of a video with 7 frames per second changes between grey and red
  at seven frames in a row, and all six rule sets analyse it
- **THEN** the Ofcom and the ISO 9241-391 results are a fail for red, as when the video is analysed
  against each of them alone

#### Scenario: A failure counts its balanced transitions at any width

- **WHEN** all six rule sets analyse a video that is 200 pixels wide in batches, and only one of
  two rule sets counts some of the transitions
- **THEN** the balanced transitions of each failure are the same as when the video is analysed
  against that rule set alone

#### Scenario: A video with a grey start

- **WHEN** a video at 24 frames per second changes at five frames in a row between two greys, holds
  still, gets its first colour at frame 50, 56 or 62 and then makes six slow changes
- **THEN** each result is the same in batches as one frame at a time, and ITU-R BT.1702-3 passes it

#### Scenario: Bright changes in a grey start

- **WHEN** a video changes in grey from black to 200 cd/m² and between states above 160 cd/m², gets its
  first colour in one corner while the rest of the picture holds still, and then changes again, and
  all six rule sets analyse it together in batches
- **THEN** NHK/JBA and the Trace Center 2024 proposal fail it, as each does alone, and the four others
  pass it

#### Scenario: WCAG counts a transition on a 720p video

- **WHEN** all six rule sets analyse `bird-720p.webm` with four threads and the default
  viewing condition
- **THEN** the first WCAG luminance count starts at 3003/30000 s and ends at 9009/30000 s
- **AND** the WCAG result equals the one obtained with one thread or with WCAG alone

#### Scenario: Three-pixel stripes swap luminance and change the WCAG verdict

- **WHEN** a 256 by 176 video shown at 384 by 264 CSS pixels has three-pixel vertical
  stripes that swap light and dark on successive frames from frame 3 to frame 15 at 25 fps
- **AND** the stripes cover columns 0 through 251 of a limited-range BT.709 video with
  luma codes 45 and 225, Cb 126 and Cr 130, and the other columns keep luma 45
- **THEN** WCAG 2.3.1 reports a luminance flash failure with one thread and with four
- **AND** the first count starts at frame 3 in both analyses

#### Scenario: Three-pixel stripes at 720p and the default viewing condition

- **WHEN** a 1280 by 720 video has such stripes over columns 0 through 1277, which swap from frame 3
  on, and is analysed at the default viewing condition
- **THEN** WCAG 2.3.1 reports a luminance flash failure with one thread, with four and when it is
  analysed alone
- **AND** the first count starts at frame 3 in all three analyses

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

### Requirement: The numbers for SDR content on bright HDR content stop

On PQ and HLG content the stages that measure NHK/JBA with its numbers for SDR content SHALL stop
once a pixel of a frame the analysis measures goes above 200 cd/m2, as ADR 0211 records.

#### Scenario: A bright first frame

- **WHEN** the NHK/JBA guideline measures PQ content whose first frame has a pixel above 200 cd/m2
- **THEN** after that frame the analysis runs no detection, count or pattern detector for the
  numbers for SDR content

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

### Requirement: A transition reaches the critical difference within 66 ms

Under the Trace Center 2024 proposal, for NHK/JBA scene changes and for one of the two luminance
counts of ITU-R, Ofcom, ISO and NHK/JBA, a pixel SHALL have a transition on a sampled comparison
when it changes to a new high or low at least the critical difference from an earlier sample,
with no intervening sample beyond that extreme. Earlier samples SHALL cover the last 66 ms and
the preceding frame, so timing starts at the first changed frame (ADRs 0194 and 0325).

#### Scenario: A rise over two frames at 30 frames per second

- **WHEN** a pixel rises by the critical difference over two frames at 24, 25 or 30 frames per
  second, and by less in each of them
- **THEN** the second of those frames has a rising transition, 33.3 to 41.7 ms after the first

#### Scenario: A rise over three frames at 30 frames per second

- **WHEN** a pixel rises by the critical difference over three frames at 24, 25 or 30 frames per
  second, and no part of the rise reaches it within two
- **THEN** no frame has a transition under the Trace Center 2024 proposal, because the third frame comes 66.7 to 83.3 ms after the
  first

#### Scenario: A rise that starts slowly

- **WHEN** a pixel at 30 frames per second rises over three frames by 2.91, 6.52 and 14.50 cd/m2
  and the critical difference is 20 cd/m2
- **THEN** the third frame has a rising transition, because the last two frames gain 21.02 cd/m2
  from the level before them

#### Scenario: The same pictures at twice the frame rate

- **WHEN** the frames of a video at 30 frames per second are each shown twice in a video at 60
  frames per second
- **THEN** every rule set gives the two videos the same verdict for flashes

#### Scenario: A rise within 66 ms at 60 frames per second

- **WHEN** a pixel rises by the critical difference over four frames at 50 or 60 frames per
  second, and by less over any three of them
- **THEN** the fourth of those frames has a rising transition, 60 or 50 ms after the first

#### Scenario: A rise that takes longer than 66 ms at 60 frames per second

- **WHEN** a pixel rises by the critical difference over five frames at 50 or 60 frames per
  second, and no part of the rise reaches it within four
- **THEN** no frame has a transition under the Trace Center 2024 proposal, because the fifth frame comes 80 or 66.7 ms after the first

#### Scenario: Seven frames at 120 frames per second

- **WHEN** a pixel rises by the critical difference over seven frames at 120 frames per second
- **THEN** the seventh of those frames has a rising transition
- **AND** a rise that needs eight frames has one at the eighth, 58.3 ms after the first
- **AND** a rise that needs nine frames, the ninth 66.7 ms after the first, has none under the
  Trace Center 2024 proposal

#### Scenario: A rise that takes exactly 66 ms

- **WHEN** a pixel rises by the critical difference over two frames, the second 66 ms after the
  first, and by less in each of them
- **THEN** the second of those frames has a rising transition
- **AND** with the second frame 67 ms after the first, it has none under the Trace Center 2024
  proposal
- **AND** how long the level before the rise was on screen changes neither

#### Scenario: A flicker with one blended frame on each side

- **WHEN** the whole frame of a video at 30 frames per second shows the 8-bit sRGB greys 0, 77,
  110 and 77 in turn, which are 0, 14.84, 31.19 and 14.84 cd/m2
- **THEN** every rule set fails for luminance flashes

#### Scenario: A slow triangle

- **WHEN** the whole frame of a video at 30 frames per second shows the 8-bit sRGB greys 0, 56,
  79, 96, 110, 96, 79 and 56 in turn, 3.75 flashes a second between black and 31.19 cd/m2 whose
  rises and falls take four frames each
- **THEN** the Trace Center 2024 proposal passes, because its 66 ms exclude the rises, and the
  other five rule sets fail

#### Scenario: Fades and dissolves

- **WHEN** a video fades between black and white over a fifth of a second or more, or dissolves
  between greys over half a second each without a hold
- **THEN** every rule set without a relaxed tier passes

#### Scenario: Black and white frames at 10 frames per second

- **WHEN** a video at 10 frames per second changes between black and white seven times within
  one second
- **THEN** every change is a transition, and every rule set without a relaxed tier fails

#### Scenario: A rise over two frames at 10 frames per second

- **WHEN** a pixel at 10 frames per second rises by the critical difference over two frames, the
  second 100 ms after the first, and by less in each of them
- **THEN** no frame has a transition under the Trace Center 2024 proposal

#### Scenario: A change after a still picture of two seconds

- **WHEN** a video shows one picture for two seconds and then changes between black and white
  seven times, 100 ms apart
- **THEN** the change that ends the still picture is the first of seven transitions within one
  second, and every rule set without a relaxed tier fails

#### Scenario: A small dip inside a rise

- **WHEN** a pixel rises, dips by less than the critical difference and rises further
- **THEN** the dip does not hide the rise, and the pixel has one run

#### Scenario: A level that holds after a step

- **WHEN** an area steps from black to white at one frame of a video at 60 frames per second and
  stays white, and a second area steps two frames later, 33.3 ms
- **THEN** the first area has no transition in the frame in which the second one steps, and the
  two are not in step under the Trace Center 2024 proposal

### Requirement: Runs are counted in a half-open second

Consecutive transitions of a pixel in the same direction, each less than one second after the one
before, SHALL form one run, which counts once, at the frame of its first transition. A transition
one second or more after the pixel's last one SHALL start a run. A pixel exceeds a transition limit at a frame when more runs than the
limit started less than one second before that frame's time or at it. Times SHALL be compared as
exact rational numbers. An interpretation, see ADRs 0044 and 0157.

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

#### Scenario: A rise exactly one second after the last rise

- **WHEN** a pixel rises at frame 2 of a video at 30 frames per second, rises again at frame 32
  and then changes six more times in turn, two frames apart
- **THEN** the rise at frame 32 starts a run, the first of seven within one second, and ITU-R
  BT.1702-3, Ofcom and ISO 9241-391 fail

#### Scenario: A rise one frame less than a second after the last rise

- **WHEN** the second rise comes at frame 31 instead and the six changes follow it in the same way
- **THEN** it continues the run of the first rise, six runs follow, and the three rule sets pass

#### Scenario: Rises less than a second apart for many seconds

- **WHEN** a pixel rises seven times, 27 frames apart at 30 frames per second, and then changes
  six times in turn within one second of the last rise, the first of them a fall
- **THEN** the seven rises are one run, which began more than five seconds before the changes,
  and the three rule sets pass

#### Scenario: A rise long after the last rise

- **WHEN** half of the frame rises at 1 s and holds its level, the other half never changes, and
  from 9 s the whole frame changes seven times in turn, 100 ms apart, the first of them a rise
- **THEN** the rise at 9 s starts a run on both halves, and ITU-R BT.1702-3 fails on the whole
  frame at the seventh change

### Requirement: The flash area is a pixel count on the whole frame

At every frame, the flash area SHALL be the pixels that each exceed the transition limit, counted
on the whole frame with no border trimmed. Pixels need not flash in step to add up, and the
transitions of different pixels never add up to one count here. The count over the whole frame that finds
flashes that move is apart from it. WCAG SHALL also apply its bound on
successive small bursts. These interpretations are recorded in ADRs 0036, 0045 and 0282.

#### Scenario: Two areas out of step

- **WHEN** two areas that each cover less than a rule set's area limit flash on alternating frames during
  overlapping bursts, each pixel with seven runs within one second, and together they cover more
  than the limit
- **THEN** the rule set fails

#### Scenario: Different pixels do not share a count

- **WHEN** two areas each have four runs within one second at different times
- **THEN** no pixel exceeds a limit of six and the rule set passes

### Requirement: A failure is an unbroken span of frames

A failure SHALL cover one unbroken span of frames at which the rule set's limits are broken. It
SHALL hold the kind of flash, the clause, the position and timestamp of its first and last frame,
its transition count, the largest flash area of the span in pixels, the pixel count of the region
the area limit is a share of, and the smallest rectangle around that area. A failure SHALL be dated
by its frames also when the rule set decides them later. This is recorded in ADR 0066.

#### Scenario: One stretch of flashing

- **WHEN** 8 of the 30 pixels of a 6 by 5 frame, the top row and the first two pixels of the
  second row, change between black and white at each of the frames 2 to 8 of a video at 30 frames
  per second
- **THEN** each rule set that measures the whole frame has one failure from frame 8 to frame 31
- **AND** it reports 7 transitions, an area of 8 of 30 pixels, the bounds of columns 0 to 5
  and rows 0 to 1, and no window

#### Scenario: Flashing that stops and starts again

- **WHEN** the same flashing happens again 100 frames later
- **THEN** a rule set has two failures, from frame 8 to 31 and from frame 108 to 131

#### Scenario: A seventh transition in the last frame

- **WHEN** a video ends with the frame of its seventh transition
- **THEN** every rule set fails with a failure at that frame

### Requirement: Input the analysis refuses

The analysis core SHALL refuse a format of 2^32 pixels or more for a rule set that measures
windows. It SHALL refuse a frame whose format differs from the analysis's, whose time base
differs from the first frame's, or whose timestamp is not after the one before. A refused frame
SHALL change nothing, and its message SHALL count the frames from 1. A video without frames SHALL
get no verdict. It SHALL refuse content in cinema-white P3 primaries with HLG (ADR 0278).

#### Scenario: PQ content

- **WHEN** an analysis is set up for content with the PQ transfer function, or with HLG in primaries
  other than cinema-white P3
- **THEN** it is set up, and every selected rule set gets a verdict

#### Scenario: HLG content in cinema-white P3 primaries

- **WHEN** an analysis is set up for content in cinema-white P3 primaries with the HLG transfer
  function
- **THEN** it is refused with an error that names the two, because no display model exists for them

#### Scenario: A timestamp that does not rise

- **WHEN** a frame has the timestamp of the frame before
- **THEN** the frame is refused, and the analysis goes on with the next valid frame

#### Scenario: The number of a refused frame

- **WHEN** the second frame of a video is refused because its timestamp does not rise
- **THEN** the message names frame 2

#### Scenario: No frames

- **WHEN** an analysis ends before any frame was given
- **THEN** it returns an error and no verdict

#### Scenario: A frame of 65,536 by 65,536 pixels

- **WHEN** an analysis against WCAG 2.3.1 or the Trace Center 2024 proposal is set up for frames
  of 65,536 by 65,536 pixels
- **THEN** it is refused as too large

### Requirement: Results are identical on every platform

Every comparison that decides a verdict SHALL use integers: luminance in units of 1/65,536 cd/m2,
chromaticity as exact fractions of integer tristimulus values, areas in pixels, window sizes
from whole micrometres or CSS pixels, time as products of timestamps and the time base. A test
SHALL pin, per rule set, a SHA3-256 digest of its verdicts, failures, warnings, windows and
interpretations on the Trace Center test videos of its sets, next to its analysis version. See
ADR 0053 and ADR 0032.

#### Scenario: A result changes

- **WHEN** a change alters any verdict, failure, warning, window or interpretation on those
  videos
- **THEN** the digest test fails until the new digest is pinned, with the rule set's analysis
  version as ADR 0032 and ADR 0329 say

#### Scenario: The videos behind each digest

- **WHEN** the digests are computed
- **THEN** those of ITU-R BT.1702-3, Ofcom and ISO 9241-391 cover 138 videos, the one of
  WCAG 2.3.1 covers 52 and the one of the Trace Center 2024 proposal 176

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
- **AND** with four frames of (204, 78, 78) on each side of it, 66.7 ms after that frame, it has
  none under the Trace Center 2024 proposal, and the other rule sets count the change between
  turning points of the red share

#### Scenario: A red change over two frames at 30 frames per second

- **WHEN** a video at 30 frames per second repeats the red primary, (204, 78, 78),
  (25, 134, 134) and (204, 78, 78)
- **THEN** the frame with (25, 134, 134) has a red transition, because it comes 33.3 ms after the
  first frame that shows a change from the red primary
- **AND** with two frames of (204, 78, 78) on each side of it, 66.7 ms after that frame, it has
  none under the Trace Center 2024 proposal, and the other rule sets count the change between
  turning points of the red share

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

### Requirement: Chromaticity distances are compared on exact fractions

The distance between two colours SHALL be compared with a rule set's chromaticity distance on the
exact fractions `u' = 4X / (X + 15Y + 3Z)` and `v' = 9Y / (X + 15Y + 3Z)` of the integer
tristimulus values, squared and cross-multiplied in integers, so that no rounding of u' and v'
decides which side of the limit a pair is on. At exactly the limit, each rule set's own
comparison decides. This is recorded in ADR 0210 and ADR 0068.

#### Scenario: The nearest squared distances on both sides of 0.2

- **WHEN** two points at whole units of 1/65,536 are 9,626 and 8,896 units apart in u' and v',
  171,798,692 square units
- **THEN** they are more than 0.2 apart
- **AND** two points 10,572 and 7,748 units apart, 171,798,688 square units, are not

#### Scenario: A limit that two points can be apart by

- **WHEN** two colours are exactly 16,384 units apart, 0.25
- **THEN** they are far enough under a distance of "0.25 or more" and not under "more than 0.25"

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** 10-bit PQ content in BT.2020 primaries flashes between the saturated red
  (600, 300, 300) and (554, 460, 408), 0.2000082 apart, which u' and v' rounded to 1/65,536
  would put 0.1999995 apart
- **THEN** every rule set fails for red flashes

### Requirement: Red flashes are counted apart from luminance flashes

Red transitions and luminance transitions SHALL each form their own runs and be counted on their
own, against the same transition limit, in the same half-open second, with the same merge
interval, the same admission rule, and the same area limit in the same window. The transitions
of the two kinds SHALL never add up to one count or to one area. This is an interpretation,
recorded in ADR 0048.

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

- **WHEN** the frames of a video at 30 frames per second repeat (25, 134, 134), the red primary and two
  frames of (204, 78, 78), so that (25, 134, 134) comes back 66.7 ms after the first frame that shows
  a change from the red
- **THEN** only the changes into red are transitions under the Trace Center 2024 proposal, they form
  one run, and the proposal passes
- **AND** ITU-R BT.1702-3, Ofcom, ISO 9241-391, NHK/JBA and WCAG 2.3.1 also count the changes out of
  red, between turning points of the red share, and fail

#### Scenario: A luminance area and a red area in step

- **WHEN** 21,632 pixels of a 1920 by 1080 frame change between black and white and 21,632
  pixels next to them between grey 127 and the red primary, in the same frames, seven times
  within one second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal pass, because neither kind fills a
  quarter of a window
- **AND** with both areas changing between black and the red primary, both fail with a luminance
  flash failure and a red flash failure

### Requirement: Failures of both kinds are listed in the order they began

A failure SHALL name its kind, luminance flash or red flash, and the clause of that kind. A
result SHALL list its failures in the order of their first frames. Where several begin at the
same frame, the failure for the flash limit of luminance flashes SHALL come first, then the
failures of a relaxed tier in the order flashes, strength, duration, then red flash failures,
then failures for scene changes.

#### Scenario: Failures of both kinds in one video

- **WHEN** a video has a luminance flash failure from frame 8, a red flash failure from frame 48,
  and failures of both kinds from frame 88
- **THEN** the result lists them in that order, with the luminance flash failure of frame 88
  before the red one

#### Scenario: What a red failure holds

- **WHEN** 8 of the 30 pixels of a 6 by 5 frame change between grey 127 and the red primary at
  each of the frames 2 to 8 of a video at 30 frames per second
- **THEN** each rule set that measures the whole frame has one red flash failure from frame 8 to
  frame 31, with the clause of its red rule, 7 transitions and an area of 8 of 30 pixels

#### Scenario: A relaxed tier and a red flash at the same frame

- **WHEN** 8 of the 30 pixels change between black and the red primary at each of the frames 2 to
  8 under the NHK/JBA guideline
- **THEN** the result lists the failure for the strength of the relaxed tier before the red flash
  failure, both from frame 8

### Requirement: A rule set says what its red rule rests on

Every rule set SHALL carry, with its red flash rule, a note with the id
`red-distance-has-thin-evidence`, one sentence for a report and the path of the decision record,
which says that the chromaticity distance of 0.2 rests on thin evidence. This is recorded in
ADR 0016 and ADR 0069.

#### Scenario: The note of a rule set

- **WHEN** a caller reads the red flash rule of ITU-R BT.1702-3, Ofcom or ISO 9241-391
- **THEN** it finds the note, whose sentence names 0.2 and thin evidence and whose record is
  ADR 0016

### Requirement: A window is measured at every position

Where a rule set limits the flash area to a share of a window, the analysis core SHALL compare
the flash area inside the window with that share at every position the window can take on the
frame, so that no position is missed. This is recorded in ADR 0049.

#### Scenario: A window at the edge of the frame

- **WHEN** a block that fails WCAG 2.3.1 by one pixel ends in the last column and row of a 1920
  by 1080 frame
- **THEN** the rule set fails

#### Scenario: An area spread over two windows

- **WHEN** two blocks that each fill exactly a quarter of a window of WCAG 2.3.1 flash 800
  columns apart
- **THEN** the rule set passes

### Requirement: A rule set can apply its area limit to each transition

Where a rule set counts a transition only when enough of a window changes in step with it, the
analysis core SHALL count the admitted transitions per pixel and fail the rule set when any pixel
exceeds the transition limit, whatever the size of the area over the limit. This is recorded in
ADR 0046.

#### Scenario: The same pixels under two rule sets with windows

- **WHEN** every fourth row of a square of 416 by 416 pixels has seven transitions within one
  second, 43,264 pixels in step
- **THEN** the Trace Center 2024 proposal fails
- **AND** WCAG 2.3.1 passes, because no window of 341 by 256 pixels holds more than 21,824 of them

### Requirement: A failure says where its area was measured

For either kind of flash, each window size SHALL use the position holding the most flash
pixels, first in row order on a tie. A failure measured in a window SHALL give that count,
the window and its 10 degree field's area in whole pixels as the region. Across sizes it SHALL
keep the largest share of a field. With a limit per transition it SHALL give all pixels over
the count and no window. Joined failures without a window SHALL keep the larger count.

#### Scenario: A failure in a window

- **WHEN** a block of 64 rows of 341 pixels and one pixel more, from column 700 and row 500 of a
  1920 by 1080 frame, changes at each of the frames 2 to 8 of a video at 30 frames per second
- **THEN** WCAG 2.3.1 has one failure from frame 8 to frame 31 with an area of 21,825 of 87,296
  pixels
- **AND** it names the window of columns 700 to 1040 and rows 309 to 564

#### Scenario: A failure of a rule set that tests each transition

- **WHEN** a block of 104 rows of 416 pixels changes at each of the frames 2 to 8
- **THEN** the Trace Center 2024 proposal has one failure from frame 8 to frame 31 with an area
  of 43,264 pixels, a region of 173,056 pixels and no window

#### Scenario: Red flash failures

- **WHEN** the two blocks change between grey 127 and the red primary
- **THEN** the failures are red flash failures with the same frames, areas, regions and windows

### Requirement: The Trace Center test videos get their listed verdict

Every Trace video SHALL be compared with its unchanged listed overall and kind verdicts under
every applicable rule set. Tests SHALL enumerate disagreements exactly, with reasons, rejecting
unlisted or stale entries. Release acceptance SHALL require the case resolution and regression
evidence of ADR 0256. Uncertain interpretations SHALL remain open until resolved by evidence or
correction. Incomplete analysis SHALL NOT count as a complete pass.

#### Scenario: Agreement per rule set

- **WHEN** the 334 videos of the seventeen sets are analysed
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 each agree with 131 of 138 lists, WCAG 2.3.1
  with 52 of 52 and the Trace Center 2024 proposal with 166 of 176
- **AND** accepting a source conflict does not increase those literal agreement counts

#### Scenario: Demonstrable source conflict

- **WHEN** the original source pixels or events contradict a listed result under the applicable rule
- **THEN** a reviewed case decision with reproducible evidence and regression protection can accept
  that difference for the reference gate without replacing the original expectation
- **AND** the decision retains the original answer, actual outcome, pinned source identity, applicable
  rule and reproducible source calculation or frame/event evidence
- **AND** the actual difference remains in the exact disagreement ledger

#### Scenario: A change over two frames that a list expects to pass

- **WHEN** a video at 30 frames per second whose list expects a pass repeats a rise or a fall
  over two frames, each step just under the critical difference and the two together over it
- **THEN** the rule sets that count more than their limit of such changes fail it, and the test
  lists the expectation as not met, with the applied qualifying-duration interpretation as its reason
- **AND** the disagreement remains unresolved for release until the required case decision resolves
  the competing readings for that rule set with source-backed distinguishing regression evidence
- **AND** listing an exception, issue or applied interpretation alone does not resolve it

#### Scenario: The kind of flash

- **WHEN** a video of a set whose list names the kind of flash is analysed
- **THEN** the failures are compared with the listed kinds, with eight explicitly listed combined-set
  videos also failing for red where their lists pass them for red because of a two-frame change
- **AND** the four of those videos whose overall failures agree still need resolution of the kind
  disagreement for release acceptance

#### Scenario: An expectation that starts to agree

- **WHEN** an overall or kind verdict listed as not met agrees with its list
- **THEN** the test fails until the stale entry is removed
- **AND** the case evidence is reviewed before the disagreement ledger is updated

#### Scenario: Analysis does not complete

- **WHEN** an applicable reference analysis cannot finish
- **THEN** it is not counted as a complete pass or resolved by labelling it a source conflict

### Requirement: HDR content uses the HDR critical difference of each rule set

Each rule set SHALL hold one critical difference for SDR content and one for PQ and HLG content.
The analysis core SHALL detect the luminance transitions of PQ and HLG content with the second
one, and of sRGB content, SDR video, content that states a display gamma of 2.2 or 2.8 and a PNG
that states a gamma with the first.

#### Scenario: The same luminances as SDR and as HDR content

- **WHEN** two states of 160 and 180 cd/m2 flash in PQ content and in sRGB content
- **THEN** ITU-R BT.1702-3 counts no transition in either, WCAG 2.3.1 counts one in the PQ
  content only, and the Trace Center 2024 proposal counts one in both

### Requirement: A verdict on HDR content names its display

A verdict on PQ content SHALL list the interpretation `pq-at-its-absolute-luminance`, and a
verdict on HLG content `hlg-on-a-1000-cd-m2-display`, under every rule set. Neither SHALL list
the interpretations of the SDR models. This is an interpretation, recorded in ADR 0090.

#### Scenario: PQ content

- **WHEN** PQ content is analysed against any rule set
- **THEN** the first interpretation of the verdict is `pq-at-its-absolute-luminance`

#### Scenario: HLG content

- **WHEN** HLG content is analysed against any rule set
- **THEN** the first interpretation of the verdict is `hlg-on-a-1000-cd-m2-display`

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

### Requirement: A failure names the limit it breaks

A failure SHALL name the limit of its clause that the video breaks: the flash limit, the flashes,
strength or duration of a relaxed tier, the limit on scene changes, or the limit of flashes that
move. One for the duration SHALL also hold the position and timestamp of the two transitions the
duration runs between. A rule set without a relaxed tier and without a rule for scene changes SHALL
have failures for the flash limit and for flashes that move only. See ADR 0087.

#### Scenario: A rule set without a relaxed tier

- **WHEN** a frame has seven transitions within one second between black and white under ITU-R
  BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391 or the Trace Center 2024 proposal
- **THEN** the failure names the flash limit

#### Scenario: A failure for the duration

- **WHEN** flashing under the NHK/JBA guideline lasts from a transition at frame 3 to one at
  frame 64 of a video at 30 frames per second
- **THEN** the failure names the duration of the relaxed tier and the frames 3 and 64 with their
  timestamps

### Requirement: A relaxed tier decides in place of the flash limit

Where a rule set has a relaxed tier, exceeding the luminance flash area limit alone SHALL NOT
cause a failure. For an area over the limit, each broken limit of the tier SHALL have its own
unbroken spans of failing frames. When a red transition refuses the NHK/JBA relaxed tier, the
rule set SHALL report the flash limit for luminance under rule 1 (3). Red flashes SHALL
keep their own flash limit. See ADR 0050, ADR 0086 and ADR 0407.

#### Scenario: Two limits of the tier broken at once

- **WHEN** flashing breaks the strength limit from frame 8 and the limit on flashes from frame 12
- **THEN** the result has one failure for each limit, in the order they began

#### Scenario: A red flash under a rule set with a tier

- **WHEN** more than a quarter of the frame has seven red transitions within one second under
  the NHK/JBA guideline
- **THEN** the rule set fails for the flash limit of its red rule

### Requirement: A pass through a relaxed tier draws a warning

A result SHALL list warnings in start order. A warning never changes the verdict. Each unbroken
span above the luminance area limit SHALL draw one warning if the relaxed tier applies and all
its limits hold throughout, and none if any frame breaks a limit or a red transition refuses
the tier. A rule set with a tier SHALL list `relaxed-tier-above-three-flashes` exactly when
that area limit was exceeded or a flash that moves needed the tier. See ADR 0087 and ADR 0407.

#### Scenario: Flashing that breaks the tier

- **WHEN** the same pixels change between black and white
- **THEN** the rule set fails for the strength and the result has no warning

#### Scenario: Three flashes

- **WHEN** a video never has more than three flashes within one second
- **THEN** the result has no warning and does not list `relaxed-tier-above-three-flashes`

### Requirement: A warning says where and when the tier was used

A warning SHALL hold its kind, the clause of the tier, the position and timestamp of the first
and last frame of its span, the largest flash area of the span in pixels, the pixel count of the
frame, and the smallest rectangle around the flash area of the span.

#### Scenario: Gentle flashing

- **WHEN** 8 of the 30 pixels of a 6 by 5 frame change between two greys 24.11 cd/m2 apart at
  each of the frames 2 to 8 of a video at 30 frames per second
- **THEN** the NHK/JBA rule set passes with one warning from frame 8 to frame 31, with the clause
  rule 1 (3), an area of 8 of 30 pixels and the bounds of columns 0 to 5 and rows 0 to 1
- **AND** the result lists `relaxed-tier-above-three-flashes`

### Requirement: A scene change is found from the strength of each transition

Where a rule set has a rule for scene changes, the analysis core SHALL count, at every frame as
it arrives, the pixels whose transition at that frame is stronger than the rule's strength limit
for the content, SDR or HDR. A transition's strength is its change from the earlier sample it is
measured against, among samples that SHALL cover the last 66 ms and the preceding frame. The
frame SHALL be a scene change when those pixels reach the rule's share of the frame (ADRs 0050
and 0325).

#### Scenario: A change that takes two frames

- **WHEN** the whole frame of a video at 30 frames per second rises from black over 25.49 cd/m2
  to 42.45 cd/m2 in two frames
- **THEN** the second frame is a scene change, because it comes 33.3 ms after the first frame of
  the rise
- **AND** with two frames of 25.49 cd/m2 before the top, the top is none, because it comes
  66.7 ms after the first frame of the rise

### Requirement: Scene changes are counted like the transitions of one pixel

A failure for scene changes SHALL be an unbroken span of frames at which more runs of scene
changes than the rule allows began within the counting window. It SHALL be a luminance flash
failure with the rule's clause, the run limit plus one, the most pixels that took part in one
scene change of the span, the pixel count of the frame, and the whole frame as its bounds. This
is recorded in ADR 0087.

#### Scenario: What a failure for scene changes holds

- **WHEN** 80 of the 100 pixels of a 10 by 10 frame change between black and white at the frames
  2, 4, 6 and 8 of a video at 30 frames per second
- **THEN** the NHK/JBA rule set has one failure from frame 8 to frame 31, with the clause rule 2,
  4 scene changes, 80 of 100 pixels and the whole frame as bounds

#### Scenario: The Trace Center's scene set

- **WHEN** the 12 videos of `scene_30fps_0p1rl` are analysed with the NHK/JBA rule set and a
  scene-change strength of 20 cd/m2 or more, the threshold the set is built around
- **THEN** a video has a failure for scene changes exactly when the set's list fails it, which
  is 4 of the 12

### Requirement: A relaxed tier and scene changes are refused next to a window

The analysis core SHALL refuse a rule set that has a relaxed tier or a rule for scene changes
together with an area limit in a window or an admission rule, because it measures both on the
whole frame from every transition. This is recorded in ADR 0087.

#### Scenario: A relaxed tier with a window

- **WHEN** an analysis is set up for a copy of the NHK/JBA rule set whose area limit is measured
  in a window, or whose transitions pass a synchrony gate or a fine-pattern test
- **THEN** it is refused with an error that names the rule set

### Requirement: The digest of the NHK/JBA guideline covers the sets it is tested on

The Trace Center's lists state no result for the NHK/JBA guideline. Its digest SHALL cover the
videos of the sets for ITU-R BT.1702-3 and those of the set for scene changes.

#### Scenario: The videos behind the digest of the guideline

- **WHEN** the digest of the NHK/JBA guideline is computed
- **THEN** it covers 150 videos: the 138 for ITU-R BT.1702-3 and the 12 of the set for scene
  changes

### Requirement: Results are the same on any number of threads

The analysis core SHALL give the same analysis, every verdict, failure, warning, window and
interpretation, whatever number of threads it is asked to use. It SHALL split the work on a frame
into bands of rows that depend on the frame size alone and combine what each band found in the
order of the bands. Without a number of threads it SHALL work on the calling thread alone. See ADR 0124
and ADR 0125.

#### Scenario: One thread and several

- **WHEN** the same frames are analysed on 1, 2, 3 and 16 threads
- **THEN** the four analyses are equal

#### Scenario: Red areas that reach their extreme on different frames

- **WHEN** two areas of 20% of the frame each flash red in step under Ofcom Annex 1, one of them
  reaches its extreme colour two frames after the other, only the count between turning points
  finds more than three flashes in a second, and the video ends during the flashing
- **THEN** the analysis on 1, 4 and 8 threads fails

#### Scenario: Red areas side by side with different colours on the way

- **WHEN** columns of 8 pixels alternate between two red flashes with different colours between low
  and red under Ofcom Annex 1, the first rise takes 100 ms and the other changes are quick, only
  the count between turning points finds more than three flashes in a second, and the video ends
  on the frame of the seventh change
- **THEN** the analysis on 1, 4 and 8 threads fails

#### Scenario: Flat steps with few edges in a row

- **WHEN** steps of two flat levels, with five or six edges in each row, move to and fro in 8-bit
  SDR video
- **THEN** the analysis on 1, 4 and 24 threads names the same interpretations

#### Scenario: No number of threads

- **WHEN** an analysis is set up without a number of threads
- **THEN** it starts no thread

#### Scenario: A system that starts no threads

- **WHEN** the system does not start the threads an analysis asks for
- **THEN** the analysis is refused with an error that says so and gives the reason of the operating
  system, such as "Resource temporarily unavailable" at a process limit

### Requirement: Extended flashing draws a warning

Under ITU-R BT.1702-3 (Annex 1, Guideline 1), Ofcom (issue of 18 July 2017, Annex 1, paragraph 2)
and ISO 9241-391:2016 (5.2.4) the analysis SHALL warn of extended flashing when the frames
near the limit last at least 4 s of a five-second span. The warning SHALL NOT change the verdict.

#### Scenario: Six seconds near the limit

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second for 6 s
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass with a warning of extended flashing, and
  WCAG 2.3.1, the Trace Center 2024 proposal and the NHK/JBA guideline pass without one

#### Scenario: Three runs a second

- **WHEN** 17 of 64 pixels change every 10 frames at 30 frames per second for 10 s, three runs in
  every second
- **THEN** no rule set warns of extended flashing

#### Scenario: A quarter of the frame

- **WHEN** 16 of 64 pixels change every 7 frames for 6 s
- **THEN** no rule set warns of extended flashing

### Requirement: The time near the limit is counted on whole frames

A frame SHALL last until the next frame begins, and the last frame until the end the file states,
or as long as the time between the last two frames where it states none, or after a time range
until the end of the margin after it. A span SHALL be the five seconds that end where a frame
begins or the last frame ends, holding the frames wholly inside it, and a video shorter than five
seconds SHALL draw no warning of extended flashing. See ADRs 0149 and 0214.

#### Scenario: Exactly four seconds near the limit

- **WHEN** 17 of 64 pixels change every 6 frames at 30 frames per second, 120 frames near the
  limit in a 10 s video
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing

#### Scenario: Under four seconds near the limit

- **WHEN** 17 of 64 pixels change every 7 frames, 114 frames near the limit in a 10 s video
- **THEN** no rule set warns of extended flashing

#### Scenario: A video of five seconds

- **WHEN** the 120 frames near the limit are in a video of 150 frames
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing

#### Scenario: A video just shorter than five seconds

- **WHEN** the 120 frames near the limit are in a video of 149 frames
- **THEN** no rule set warns of extended flashing

#### Scenario: A last frame held until five seconds

- **WHEN** 17 of 64 pixels change every 200 ms from 200 ms to 4,800 ms, the last frame starts at
  4,900 ms, and the video states that it ends at 5,000 ms
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing
- **AND** with the end at 4,999 ms, or with no end stated, no rule set warns

### Requirement: The warning of extended flashing covers the frames near the limit

The warning SHALL run from the first frame near the limit of the first span that warns to the
last frame near the limit of the last one, spans whose frames near the limit overlap or touch
SHALL make one warning, and its area SHALL be the largest flash area of those frames. The
warnings of luminance and of red flashes whose frames overlap or touch SHALL be one warning.

#### Scenario: One warning for one stretch of flashing

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  of an 8 s video
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 28 to frame 183 with 17
  of 64 pixels

#### Scenario: The largest area

- **WHEN** 3 more pixels change with those 17 from frame 70 to frame 140
- **THEN** the one warning runs from frame 28 to frame 183 with 20 of 64 pixels

#### Scenario: Luminance and red flashing at once

- **WHEN** 17 of 64 pixels change between black and white and 17 others between grey 127 and the
  red primary, both every 7 frames at 30 frames per second from frame 7 to frame 175 of an 8 s
  video
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 28 to frame 183 with 17
  of 64 pixels

#### Scenario: Two stretches more than five seconds apart

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  and from frame 400 to frame 568 of a 20 s video
- **THEN** ITU-R BT.1702-3 has two warnings of extended flashing, from frame 28 to frame 183 and
  from frame 421 to frame 576

#### Scenario: Frames near the limit that no five seconds hold together

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 84
  and from frame 200 to frame 277 of a 10 s video, 4.33 s near the limit in all
- **THEN** no rule set warns of extended flashing

#### Scenario: A part of the picture that is near the limit at some frames only

- **WHEN** the upper half of a 128 by 64 video changes at every third frame at 15 frames per second
  for 10 s, and its lowest quarter four times within 15 frames and then not for two seconds, again
  and again
- **THEN** the warning of extended flashing of ITU-R BT.1702-3 gives the same area and place in
  batches as one frame at a time, with the lowest quarter in it

### Requirement: A time range reads the span of the warning before it

Under a rule set that warns of extended flashing, a time range SHALL read at least the five
seconds of the span before the range, plus two counting windows and the intervals each frame of
the span looked back over, so that every frame of the span counts the runs a check of the whole
file counts there. The warning SHALL hold the frames of the range only.

#### Scenario: Flashing that began before the range

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second up to frame 322 of 14 s,
  and the range starts at 9 s
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 270 to frame 330

#### Scenario: A range after the flashing

- **WHEN** the range of the same video starts at 12 s
- **THEN** ITU-R BT.1702-3 has no warning of extended flashing

### Requirement: A failure for luminance flashes counts its balanced transitions

For each failure for luminance flashes the analysis SHALL add up over its frames the admitted
transitions of the pixels with more runs within one second than the flash limit allows, on the
whole frame, and those of them that are balanced. Under a relaxed tier these SHALL be the pixels
over the flash limit. This is a measurement of seizurecheck's own, recorded in ADR 0158
(`docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`).

#### Scenario: A flash of the whole frame

- **WHEN** a frame of 240 by 135 black pixels changes to white and back at every frame for 20
  frames at 30 frames per second
- **THEN** the failure under ITU-R BT.1702-3 runs from frame 7 to frame 19 and has 421,200
  transitions, none of them balanced

#### Scenario: Lights in two groups that are lit in turn

- **WHEN** squares of 4 pixels in two groups on a frame of 240 by 135 are lit in turn, with a
  change every two frames for 40 frames
- **THEN** the failure runs from frame 14 to frame 39 and has 210,600 transitions, all balanced

#### Scenario: A time range

- **WHEN** lights that are lit in turn fail from frame 14 to frame 59 of a video with 372,600
  transitions, and the analysis is limited to the time from 1 s to 1.5 s
- **THEN** the failure of the time range runs from frame 30 to frame 45 and has the 129,600
  transitions of those frames

### Requirement: Balanced transitions lie in boxes that balance

The analysis SHALL cut the frame into boxes on a fixed grid from its top left corner, 128 pixels
a side at 1920 by 1080 and scaled with the frame like a window (ADR 0049). The transitions of a
box at a frame SHALL be balanced when the rising and the falling ones differ by a quarter of their
number or less. The counts of a box SHALL be the same on any number of threads.

#### Scenario: A box at the balance limit

- **WHEN** 160 pixels of each box of 256 turn one way and the other 96 the other way at each
  change
- **THEN** all transitions of the failure are balanced

#### Scenario: A box past the balance limit

- **WHEN** 161 pixels of each box of 256 turn one way and the other 95 the other way at each
  change
- **THEN** no transition of the failure is balanced

#### Scenario: A box that lies in two bands of rows

- **WHEN** on a frame of 480 by 270 the upper half of each box of 32 pixels is lit when the lower
  half is dark, and the frames are analysed on 1, 2, 3 and 16 threads
- **THEN** each analysis finds all 1,490,944 transitions of the failure balanced

### Requirement: Some failures have no balanced transitions

Under every rule set, a failure whose flash area has fewer transitions over its frames than one
box has pixels, a failure for red flashes, a failure for scene changes and one for a flash that moves SHALL have no balanced
transitions.

#### Scenario: As many transitions as one box has pixels

- **WHEN** under the Trace Center 2024 proposal on a frame of 1920 by 1080 a failure's flash area
  has 16,384 transitions over its frames, the pixels of one box of 128 by 128
- **THEN** the failure has 16,384 transitions, none of them balanced

#### Scenario: One transition fewer

- **WHEN** such a failure's flash area has 16,383 transitions
- **THEN** the failure has no balanced transitions and names no interpretation

#### Scenario: A red flash and a scene change

- **WHEN** a video fails for red flashes alone, or for scene changes alone
- **THEN** the failure has no balanced transitions

### Requirement: A failure names that motion counts as flashing from one eighth on

A failure SHALL name the interpretation `motion-counts-as-flashing` when at least an eighth of its
transitions are balanced, and its rule set's result SHALL list the interpretation exactly when
one of its failures names it. The interpretation SHALL point at ADR 0140
(`docs/adr/0140-motion-stays-in-the-flash-count.md`). One eighth is the point from which a report
says so and no line between motion and flashing, as ADR 0158 records.

#### Scenario: Exactly one eighth

- **WHEN** a failure has 212,992 transitions of which 26,624 are balanced
- **THEN** the failure names the interpretation and its rule set lists it

#### Scenario: Just under one eighth

- **WHEN** a failure has 213,005 transitions of which 26,624 are balanced
- **THEN** the failure names no interpretation and its rule set does not list it

### Requirement: The words of the interpretation claim no cause

The words of `motion-counts-as-flashing` SHALL say that motion, areas that flash in opposite
directions, lights that are lit in turn and noise make balanced transitions, that they all count
as flashing, that the verdict is a fail either way, that a failure from motion alone may
be a false alarm, that flashing is real where an area lights up and goes dark in place, and that
the still frames show which it is. They SHALL NOT say that a failure is motion. Refer to ADR 0158,
0166 and 0289.

#### Scenario: The words

- **WHEN** a failure names `motion-counts-as-flashing`
- **THEN** its words name motion, areas that flash in opposite directions, lights that are lit in
  turn and noise, the verdict, and the still frames
- **AND** they say "Where motion alone made them, the failure may be a false alarm. Where an area
  lights up and goes dark in place, the flashing is real."
- **AND** they do not say that the failure is motion

#### Scenario: Words that flash against their background

- **WHEN** a checkerboard of 4 pixel squares fills a frame of 240 by 135 and swaps black and
  white every two frames for 40 frames, so that each square turns the other way from the squares
  next to it, and the video is checked against ITU-R BT.1702-3
- **THEN** the failure from frame 14 to frame 39 has 421,200 transitions, all of them balanced,
  and names `motion-counts-as-flashing`
- **AND** with squares of 2 pixels on a frame of 480 by 270 for 60 frames, each failure for
  luminance flashes under every rule set has all of its transitions balanced and names the
  interpretation

### Requirement: Balanced transitions change no result

Counting balanced transitions SHALL NOT change a verdict, a failure's span, limit, count or
area, a warning or a window, and it SHALL NOT raise an analysis version.

#### Scenario: The digests of the results

- **WHEN** the test videos whose results are pinned by a digest are analysed, and
  `motion-counts-as-flashing` is left out of the lists of interpretations they digest
- **THEN** every digest has the value it had before balanced transitions were counted

### Requirement: A failure for scene changes in a time range keeps the area of its scene changes

In an analysis of a time range, a failure for scene changes that the range reports from its first
frame SHALL still start there, and its area SHALL be the most pixels of one scene change among all
its frames the analysis read, those of the margin before the range included. This is recorded in
ADR 0173.

#### Scenario: A time range that starts inside a failure for scene changes

- **WHEN** the whole 4 by 4 frame of a video at 30 frames per second changes between black and
  white at the frames 30, 32, 34 and 36, and the NHK/JBA rule set analyses the time range from
  1.5 s, whose frames hold no scene change
- **THEN** the range has one failure for scene changes, from frame 45 to frame 59, with all 16
  pixels as its area, as the failure of the whole video from frame 36 to frame 59 has

### Requirement: A failure says which lenient readings remove it

For each failure the analysis SHALL give the evaluated lenient readings that each remove it alone,
and whether the evaluated readings of the interpretations the verdict relied on remove it
together. A reading removes a failure when no frame of its span breaks the limit under it. Each
rule set SHALL get a verdict under the lenient readings it evaluates. The verdict and the
failures SHALL be those of the readings seizurecheck applies (ADR 0165).

#### Scenario: A reading that removes a failure alone

- **WHEN** a pixel rises after a pause longer than the counting window and that rise starts the
  run that puts the count over the limit, under a rule set without a relaxed tier
- **THEN** the failure rests on `runs-in-a-half-open-second` and is removed under the lenient
  readings together

#### Scenario: A run after a pause has left the window

- **WHEN** a pixel had a run after a pause longer than the counting window, and at every frame of a
  failure that run has left the window and the later ones alone put the count over the limit
- **THEN** the failure doesn't rest on `runs-in-a-half-open-second`
- **AND** the result is the same whether the frames are analysed in batches or one at a time

#### Scenario: A failure two readings remove only together

- **WHEN** an Ofcom failure needs both a run started by an expired direction and rises 360 ms or
  more apart whose falls are close
- **THEN** it rests on neither alone and is removed under the lenient readings together

#### Scenario: A red flash where the text has no red rule

- **WHEN** a red flash that is no luminance flash fails ITU-R BT.1702-3, Ofcom or NHK/JBA
- **THEN** the failure rests on `red-flash-by-the-iso-definition`

#### Scenario: A failure that remains

- **WHEN** a luminance flash failure remains under every evaluated reading
- **THEN** it names the interpretations of its rule set and kind that the verdict relied on and
  whose lenient readings seizurecheck does not evaluate

### Requirement: Frame numbers stop at 2^30 - 1

The analysis SHALL number frames up to 2^30 - 1 and SHALL end with an error and no verdict at a
later frame, so that no frame number wraps.

#### Scenario: The last frame number

- **WHEN** a run is stored at frame 2^30 - 1
- **THEN** it keeps its frame, its direction and its mark

#### Scenario: A frame after the last frame number

- **WHEN** a frame comes after frame 2^30 - 1
- **THEN** the analysis ends with an error

### Requirement: The selected presentation is the measured sequence

When the field presentation measures a file, the analyzer SHALL receive the prepared
progressive samples once, for both flash and pattern measurements, in an analysis of its own
next to that of the stored pictures. The stored-picture results SHALL not change. From the first
release on, a change of verdict SHALL raise each affected rule set's analysis version under
ADR0032.

#### Scenario: A temporal field flash

- **GIVEN** the same generated interlaced source and a supported exact source cadence
- **WHEN** stored-picture analysis passes and the field presentation fails
- **THEN** the rule set fails and the report names the model and the measurement of the failure
- **AND** no rule threshold or reference verdict is changed to obtain that result

#### Scenario: A stationary pattern survives reconstruction

- **GIVEN** equal source fields holding a stationary pattern in the supported spatial band
- **WHEN** the field presentation is analyzed
- **THEN** the pattern failure is reported with the same source-identity contract as flash failures

### Requirement: The broadcast rule sets also count luminance transitions between turning points

ITU-R BT.1702-3, Ofcom Annex 1, ISO 9241-391 and the NHK/JBA guideline SHALL count luminance
transitions in two ways, apart: within 66 ms of the first frame that shows the change, and once a
change reaches the critical difference from the pixel's last turning point, however long it
takes. A frame SHALL fail a limit when either count breaks it, and a result SHALL report the
larger count. This is an interpretation recorded in ADR 0325.

#### Scenario: A slow triangle at three flashes a second and more

- **WHEN** the whole frame shows a triangle wave between black and 8-bit sRGB grey 110 that
  rises and falls over the same number of frames, 3.75 flashes a second at 60 frames per second
- **THEN** the four rule sets fail
- **AND** at three flashes a second, at 24, 30 or 60 frames per second, they pass

#### Scenario: One slow change among fast ones

- **WHEN** the whole frame at 30 frames per second rises from black to grey 110 over eight
  frames and falls back in one, 3.33 times a second
- **THEN** ITU-R, Ofcom, WCAG and ISO fail, the Trace Center 2024 proposal passes, and the NHK/JBA
  guideline passes under its relaxed tier

#### Scenario: A slow full swing

- **WHEN** the whole frame swings between black and white as a triangle wave of 1.88 flashes a
  second
- **THEN** every rule set passes for flashes, and the NHK/JBA guideline fails for scene changes
  alone

#### Scenario: A slow rise before three flashes

- **WHEN** the whole frame at 24 frames per second rises from black to 60.11 cd/m2 over 750 ms
  and then flashes three times to black and back
- **THEN** ITU-R, Ofcom, WCAG and ISO fail, because the rise is the first of seven transitions,
  and the Trace Center 2024 proposal passes

#### Scenario: A slow rise less than a second before a burst

- **WHEN** the whole frame at 30 frames per second rises from black to grey 110 over eight
  frames, holds for ten, and then changes seven times between grey 110 and white, four frames
  apart, the first a rise
- **THEN** WCAG passes, because between turning points the burst's first change continues the run
  of the slow rise, and every other rule set fails, because within 66 ms the slow rise is no
  transition and all seven changes count
- **AND** every frame that fails ITU-R, Ofcom, ISO or NHK/JBA when they count within 66 ms alone
  fails them

#### Scenario: Scene changes keep the 66 ms

- **WHEN** the whole frame makes four changes of 41 cd/m2 under the NHK/JBA guideline, each in
  one step
- **THEN** the guideline fails for scene changes
- **AND** when the two middle changes are made in two steps 167 ms apart, it passes

### Requirement: The two counts of a broadcast rule set make one result

Under the four broadcast rule sets, failures of one limit under the two counts whose frames
overlap or follow each other SHALL be one failure. Its balanced transitions SHALL add up those of
the failures it joins that share no frame, each kept when it fills a box, chosen to give the most
transitions, then the most balanced ones. A warning of the relaxed tier SHALL go when the tier broke a limit under the other
count on its frames. This is recorded in ADR 0325.

#### Scenario: Two failures of the luminance flash limit that overlap

- **WHEN** under one count a failure of the luminance flash limit covers frames 5 to 9 with 300
  transitions, 100 of them balanced, and under the other count frames 7 to 12 with 500
  transitions, 50 of them balanced
- **THEN** the result has one failure from frame 5 to frame 12 with 500 transitions, 50 of them
  balanced

### Requirement: The broadcast rule sets count red transitions as WCAG does

ITU-R BT.1702-3, Ofcom Annex 1, ISO 9241-391 and the NHK/JBA guideline SHALL count red
transitions by sampled comparisons within 66 ms, by synchronized excursions along one
linear-light RGB component and by synchronized excursions between turning points of the red
share, each counted apart. The two gradual counts SHALL read every pixel with a transition, as
these rule sets count the flash area per pixel (ADR 0325).

#### Scenario: A gradual red flash

- **WHEN** the full frame makes a gradual red flash that WCAG fails, along one component or on a
  curved path
- **THEN** the four rule sets fail it for red flashes too

#### Scenario: A slow red change after a colour that came back

- **WHEN** a video at 25 frames per second shows a weak red, a brown close to it, an orange, the
  brown again for ten frames, then turns slowly into a full red and changes six times quickly
  between the two
- **AND** the last change comes 24 frames after the last frame of the brown that was held
- **THEN** WCAG 2.3.1 and the four rule sets fail it for red flashes
- **AND** they pass it when the last change comes one frame later

#### Scenario: A red flash through four colours

- **WHEN** the full frame goes through the cycle of four colours that WCAG fails, in either
  direction
- **THEN** the four rule sets fail it for red flashes too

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

### Requirement: The second red test also determines eligibility for the NHK/JBA relaxed tier

The second red test SHALL affect only red flashes and, under NHK/JBA rule 1 (3), refusal of the
relaxed tier and its effect on the warning. When the luminance flash area exceeds a quarter of
the frame, a red transition under either test on a pixel in that area in the same second rules
out the tier (ADR 0407). With two red tests the count timelines SHALL come in the order
luminance, red, scene changes. Other content SHALL keep the order of ADR 0325. See ADR 0334.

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

#### Scenario: Only the BT.709 red test refuses the relaxed tier

- **WHEN** gentle luminance flashing would pass through the NHK/JBA relaxed tier and the only
  red transition inside the flash area is one that the BT.709 test alone counts
- **THEN** the rule set fails at the luminance flash limit under rule 1 (3)
- **AND** a control clip with the same gentle flashing and no red transition under either test
  passes with a relaxed-tier warning

### Requirement: A red failure of both red tests is one failure

A red failure under both tests SHALL cover both spans in one, with the larger flash area and
the rectangle around both. Equal areas SHALL take the first window in row order. Across tests
and windows of a stated screen, the Trace Center 2024 proposal SHALL take the focus of the
earlier failure. If both start together it SHALL take the focus holding more pixels over the
limit, then the first in row order (ADR 0334 and ADR 0445).

#### Scenario: A Trace focus where both tests begin at one frame

- **WHEN** on a 192 by 108 frame of 10-bit narrow-range PQ content in BT.2020 primaries at 30
  frames per second, 441 pixels in columns 10 through 30 and rows 10 through 30 change between
  (544, 457, 311) and (600, 300, 300), which the own test alone counts, and 484 pixels in
  columns 130 through 151 and rows 60 through 81 between (64, 64, 748) and (544, 457, 311),
  which the BT.709 test alone counts, both at each of the frames 2 to 8
- **THEN** the Trace Center 2024 proposal has one red failure from frame 8 with an area of 484
  pixels, and its focus starts at column 110, row 40
- **AND** with the first block changing at each of the frames 1 to 7, the failure begins at
  frame 7 and its focus starts at column 0, row 0

#### Scenario: Two windows with the same area under WCAG

- **WHEN** on such a frame two blocks of 20 by 15 pixels in rows 30 through 44 change at each of
  the frames 2 to 8, the one from column 130 between (544, 457, 311) and (600, 300, 300) and the
  one from column 10 between (64, 64, 748) and (544, 457, 311)
- **THEN** WCAG 2.3.1 has one red failure with an area of 300 pixels that names the window of
  columns 0 to 34 and rows 19 to 44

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

### Requirement: A frame is near the limit for each kind of flash on its own

A frame SHALL be near the limit for luminance flashes, and apart from them for red flashes, when
its pixels with four or more runs of that kind in the last second exceed the rule set's area
limit, or when its pixels over the count limit for that kind cover more than 1.5% of the frame.
The texts give no number, so this measure is an interpretation, see ADRs 0051, 0448 and 0472.

#### Scenario: Red flashing near the limit

- **WHEN** 17 of 64 pixels of 8-bit sRGB change between grey 127 and the red primary, which are
  as bright as each other, at the times of the scenarios of the time near the limit
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 warn of extended flashing where the same
  changes between black and white draw the warning, and nowhere else

#### Scenario: More than 1.5% of the frame over the count limit

- **WHEN** 4 of 200 pixels change every second frame at 25 frames per second for 10 s
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass with a warning of extended flashing

#### Scenario: Exactly 1.5% of the frame over the count limit

- **WHEN** 3 of 200 pixels change every second frame at 25 frames per second for 10 s
- **THEN** no rule set warns of extended flashing

#### Scenario: A small area at the count limit

- **WHEN** 4 of 200 pixels change every 5 frames at 30 frames per second for 10 s, six runs in
  every second
- **THEN** no rule set warns of extended flashing

#### Scenario: A small area under the strength limit

- **WHEN** 4 of 200 pixels of 8-bit sRGB change between black and grey 80, about 14 cd/m2, every
  second frame at 30 frames per second for 10 s
- **THEN** no rule set warns of extended flashing

#### Scenario: Four seconds over the count limit on a small area

- **WHEN** 4 of 200 pixels change every second frame at 30 frames per second for 4 s
- **THEN** no rule set warns of extended flashing, as the video has no five-second span
- **AND** the same flashing for 6 s draws the warning

#### Scenario: A small flash that moves

- **WHEN** a patch over 10 of 200 columns changes every second frame at 30 frames per second for
  10 s and moves 5 columns a frame
- **THEN** no rule set warns of extended flashing
- **AND** the same patch draws the warning of ITU-R BT.1702-3, Ofcom and ISO 9241-391 where it stands still

### Requirement: A possible flash on a moving object draws a warning

Under every rule set the analysis SHALL warn of a possible flash on a moving object when the lit
area of the frame has more swings within the counting window than the rule set's transition limit.
The warning SHALL NOT change the verdict. It is left for the flashes that the count over the whole frame does
not find, and for one that broke a limit of a relaxed tier only in the margin of a time range. See ADRs 0463, 0465
and 0600.

#### Scenario: A flashing object crosses the picture

- **WHEN** a patch over 30% of a 480 by 270 frame changes between white and black every two frames at 30 frames per
  second and jumps 156 columns, more than its own width, before each flash
- **THEN** all six rule sets pass, each with a warning of a possible flash on a moving object

#### Scenario: A flashing object that moves slower

- **WHEN** the same patch moves 15 columns a frame instead
- **THEN** all six rule sets fail, and none warns of a possible flash on a moving object

#### Scenario: The object never disappears

- **WHEN** the patch that jumps changes between white and a mid grey on black
- **THEN** all six rule sets pass, each with the warning

#### Scenario: A steady object

- **WHEN** the patch moves 15 columns a frame and stays white
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Three flashes a second

- **WHEN** the patch changes every five frames
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Movement without a flash

- **WHEN** a random texture or stripes of 30, 120 or 240 pixels move across the frame
- **THEN** no rule set warns of a possible flash on a moving object

### Requirement: The lit area and its swings

A pixel SHALL turn up or down when its luminance reaches the rule set's critical difference from its
last turning point. The lit area SHALL be the pixels that turned up less those that turned down,
since the first frame. A swing SHALL be a change of the lit area over the area of the warning, up and
down in turn.

#### Scenario: The background moves too

- **WHEN** a patch that flashes and jumps lies over a random texture that moves
- **THEN** all six rule sets warn of a possible flash on a moving object

### Requirement: The area of a possible flash on a moving object

A swing SHALL exceed the area limit of a rule set that measures the whole frame, and a tenth of the
frame under one that measures a window, whose own limit it SHALL exceed too. The area is measured
on a sample of the pixels, one in each cell of a grid.

#### Scenario: Between a tenth and a quarter of the frame

- **WHEN** a patch that covers 11% or 24% of the frame flashes 7.5 times a second, in three places in turn
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal warn, and the other four rule sets do not

#### Scenario: A window whose own limit is larger

- **WHEN** the video is shown at 480 by 270 CSS pixels, where the limit of WCAG 2.3.1 is 17% of the
  frame, and the patch covers 14% or 20% of the frame
- **THEN** WCAG 2.3.1 warns for 20% and does not for 14%

#### Scenario: Under a tenth of the frame

- **WHEN** the patch covers 9% of the frame
- **THEN** no rule set warns of a possible flash on a moving object

### Requirement: Flashing the verdict has judged draws no warning of a moving flash

A frame where the pixels that turned more often than the transition limit within the counting window
are over the area themselves SHALL NOT start or extend a warning of a possible flash on a moving
object. A warning that begins at most one second before a failure of the rule set for luminance
flashes, or before its warning of flashes that stay within the relaxed tier, and ends at most one
second after it SHALL be dropped. A failure for scene changes SHALL NOT drop one.

#### Scenario: The object stands still

- **WHEN** a patch over 30% of the frame flashes 7.5 times a second and does not move
- **THEN** all six rule sets fail, and none warns of a possible flash on a moving object

#### Scenario: The object stands still and then moves

- **WHEN** the same patch flashes for one second where it is, and then goes on flashing for more than
  two seconds and jumps past its own width before each flash
- **THEN** all six rule sets fail, and each warns of a possible flash on a moving object that ends
  more than a second after its last failure

#### Scenario: A small light fails during the whole passage

- **WHEN** a light over 3.2% of the frame flashes in one place, and a patch flashes and jumps
  during that time
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal fail without the warning, and the other four
  rule sets pass with it

#### Scenario: Flashes in the relaxed tier

- **WHEN** an area over a quarter of the frame flashes 3.5 times in a second within every limit of
  the relaxed tier of the NHK/JBA guideline, and one of its pixels changed once more before that
- **THEN** the NHK/JBA guideline passes and warns of the relaxed tier alone

#### Scenario: Flashes that merge

- **WHEN** a whole frame changes between black and white on every frame at 144 frames per second
- **THEN** ISO 9241-391 fails at the onset and does not warn of a possible flash on a moving object

### Requirement: The warning of a possible moving flash gives its time, area and place

The warning SHALL start at the first swing it counts and end at the last frame whose counting
window holds more swings than the transition limit. It SHALL give the largest swing as its area,
and the rectangle around the pixels that turned in the frame that took each swing over the area. A
time range SHALL cut the warning to the part that lies in it, before a failure in the range can drop
it.

#### Scenario: A range inside the flashing

- **WHEN** a patch flashes and jumps from 2 s to 4 s, and the time range is 3 s to 3.5 s
- **THEN** the warning starts and ends with the range

### Requirement: A flash that moves is counted over the whole frame

Every rule set SHALL also count the changes of the whole frame. A change SHALL go on from an earlier one in the other
direction within one second when more than half of the pixels of each lie in the cells of the other. A row of more such
changes within one second than the transition limit SHALL be a failure with the smallest area of the row, under a relaxed
tier only as "A flash that moves is held against the relaxed tier" says. This is an interpretation, recorded in ADR 0465.

#### Scenario: A flashing patch that moves

- **WHEN** a white patch over 300 of 1,000 columns flashes against black, changes at every second frame at 30 frames per
  second and moves 30 columns a frame, for 23 frames
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail with an area of 30% of the frame

#### Scenario: The same frames from a sheet under steady light

- **WHEN** a sheet with white and black bands slides past so that it gives the frames of that patch
- **THEN** it gets the same result

#### Scenario: A quarter of the frame

- **WHEN** the patch covers 250 of the 1,000 columns
- **THEN** the four rule sets pass, and with 251 columns they fail

#### Scenario: Seven changes in one second

- **WHEN** the last of seven changes of a patch that moves comes less than a second after the first
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 fail, and when it comes a second after the first they pass

#### Scenario: Lights in turn

- **WHEN** lights over 30% of the frame come on one after the other and each shares less than half of its area with the
  last
- **THEN** the count over the whole frame finds nothing

#### Scenario: An object under steady light

- **WHEN** the patch moves and stays white
- **THEN** the four rule sets pass

### Requirement: An object that moves between two changes

A change SHALL also go on from an earlier one that shares more than half with it where the object would be if it went
on as it moved while it was last shown. This is an interpretation, recorded in ADR 0465.

#### Scenario: A patch that moves on while it is hidden

- **WHEN** a white patch over 26% of the frame changes at every second frame at 30 frames per second and moves so that it
  comes back sharing 48% with the place it was last seen in
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 fail

#### Scenario: A patch that jumps while it is hidden

- **WHEN** the patch stands still while it is seen and comes back sharing 48% with that place
- **THEN** the three rule sets pass

### Requirement: An edge on the move is no flash

A change SHALL NOT count when it lies beside the last one in its direction, shares at most half with it in place but
more than half once the last one is moved by the way between their centres, and nothing has changed the other way in the
place of the last one since. This is an interpretation, recorded in ADR 0465.

#### Scenario: A pan over wide bars

- **WHEN** white bars of 226 columns, 246 apart, slide 38 columns a frame across a frame of 480 by 270, so that each place
  flashes 2.4 times a second
- **THEN** all six rule sets pass

#### Scenario: A small flash over a fast pan

- **WHEN** a patch over 9.9% of the frame flashes and moves over grey bars that slide the other way, 32 columns a frame
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal fail
- **AND** the same patch under steady light passes under all six rule sets

#### Scenario: An object under steady light that comes round again

- **WHEN** a white patch over 30% of a 480 by 270 frame crosses it again and again at 62 columns a frame, so that it
  passes each place just under three times a second
- **THEN** all six rule sets pass

### Requirement: The changes of a frame

All luminance transitions of a frame in one direction SHALL form a change, and so SHALL each part of them that is
connected on cells of 8 by 8 pixels, smaller on a small frame. A change SHALL count only when it is over the rule set's
area limit on its own, on the whole frame or within one window, and when at most half as many pixels change the other
way in the same frame, for a part in the rectangle around it. This is an interpretation, recorded in ADR 0465.

#### Scenario: A picture that slides

- **WHEN** stripes slide across the picture, so that as many pixels brighten as darken in each frame
- **THEN** no change of the frame counts

#### Scenario: An object behind bars

- **WHEN** a patch that flashes and moves behind bars shows over 30% of the frame, in pieces that are each under the
  area limit
- **THEN** the pieces form one change, and ITU-R BT.1702-3 fails

### Requirement: A flash that both counts find is reported once

A failure of the count over the whole frame SHALL be left out of the result where a failure of the rule set for
flashes of single pixels of the same kind, luminance or red, lasts from its start to its end.

#### Scenario: A patch that stands still

- **WHEN** the patch flashes in one place
- **THEN** the rule set has one failure, for the flash limit

#### Scenario: A patch that stands still and then moves

- **WHEN** a patch over 30% of the frame flashes 3.75 times a second in one place for a second and goes on flashing
  while it moves away
- **THEN** every rule set has a failure for flashes that move that lasts until the patch has left, and draws no warning
  of a possible flash on a moving object

#### Scenario: A red patch that stands still

- **WHEN** a patch flashes between red and an equally bright grey in one place
- **THEN** the rule set has one failure, for red flashes and the flash limit

### Requirement: A failure for a flash that moves rests on that reading

A failure of the count over the whole frame SHALL rest on the interpretation `a-flash-that-moves-counts`, whose lenient
reading is the count of each pixel alone. A result SHALL list the interpretation only when it holds such a
failure. The other lenient readings SHALL be named as not evaluated for it.

#### Scenario: Only the count over the whole frame fails

- **WHEN** the patch that moves is the only flash of a video
- **THEN** the failure rests on `a-flash-that-moves-counts`, and the verdict under the lenient readings is a pass

### Requirement: Record the colours of a sampled red transition

For a sampled red flash failure, the analysis SHALL give both endpoint luminances
under its photometric model when all sampled transitions on the first failing frame
share a pair of colours. It SHALL withhold the pair if the range cuts the start,
the WCAG exemption for two small bursts just ended or a pixel returned below the
ISO upper bound through expiry. The evidence SHALL leave the
red test and count unchanged, as ADR 0457 records.

#### Scenario: A comparison skips an intervening colour

- **WHEN** the sampled change is from red through nearly red to cyan
- **THEN** the luminances belong to red and cyan

#### Scenario: A held patch and an unrelated change

- **WHEN** a held red patch drops from 130 changes to 129 at frame 145 and a separate pixel changes
- **THEN** the new ISO failure gives no pair for that separate pixel

#### Scenario: A very dark red against black

- **WHEN** the 10-bit narrow-range BT.709 red of issue 426 alternates with black
  every two frames at 25 frames per second for two seconds
- **THEN** the four rule sets that measure it on BT.1886 fail for red flashes and
  report the red's luminance and zero for black
- **AND** Ofcom and ISO pass

#### Scenario: The other colour is brighter

- **WHEN** the same red alternates with reference white
- **THEN** the BT.1886 red flash failures identify the dimmer endpoint as the saturated red

### Requirement: The flash map of a rule set

When the caller asks for it, the result of a rule set SHALL give how many luminance and how many
red transitions it took into account for its flash limits in each square cell of the picture, added
up over the video or the time range, and none when there was no such transition. The side of a cell SHALL be the
longer side of the picture divided by 32, rounded up.

#### Scenario: A flash confined to one corner

- **WHEN** a video of 320 by 180 pixels flashes in its top left corner alone
- **THEN** the cells of that corner hold its transitions
- **AND** every other cell holds 0

#### Scenario: A video without transitions

- **WHEN** a rule set counts no transition in the video
- **THEN** its result has no flash map

### Requirement: What a flash map counts

Changes of a pixel that go on in one direction SHALL be one transition of the flash map, as they are
against the flash limit. Fast flashes that a rule set merges SHALL each be in the map. Transitions
the rule set leaves out of its count SHALL stay out of it. Where a verdict rests on several readings, a cell SHALL hold the largest number of any. The
choice is recorded in
`docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`.

#### Scenario: A change in steps

- **WHEN** a pixel brightens in three steps within one second, each of them a transition
- **THEN** the map counts one transition for it

### Requirement: The core finds slow inversions of the picture

Where a rule set counts slow inversions, the analysis core SHALL also count, at every frame as it
arrives, the pixels with a transition between turning points that is stronger than the strength limit
of its rule for scene changes, and SHALL find in them the inversions that undo the change of the
picture before them. The number of threads SHALL NOT change what it finds. Refer to ADR 0530
(`docs/adr/0530-an-inversion-counts-however-long-it-takes.md`).

#### Scenario: Slow inversions in a batch

- **WHEN** a checkerboard over the whole frame of a video at 25 frames per second inverts every 6
  frames in two steps 120 ms apart
- **THEN** the NHK/JBA guideline fails for scene changes
- **AND** the result is the same with one thread and with four

### Requirement: The largest flash area within the area limit

For a rule set whose area limit is a share of the whole frame, the result SHALL give, per kind of
flash, the largest flash area of a reported frame and the first frame that had it. The flash area is
the pixels with more transitions within the counting window than the flash limit allows. For any other
rule set the result SHALL say that it does not measure the area. Refer to ADR 0531
(`docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`).

#### Scenario: A flash just within the limit

- **WHEN** 24% of the frame flash with seven changes, the last one at frame 14, and the rest is black
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline pass and give a largest
  luminance flash area of 24% of the frame at frame 14

#### Scenario: A rule set that measures its area in a window

- **WHEN** WCAG 2.3.1 and the Trace Center 2024 proposal check a video, with a flash or without one
- **THEN** neither result has a list of largest flash areas

#### Scenario: A flash under grain

- **WHEN** 10% of the frame flash with seven changes and the rest changes at every frame by less than
  the critical difference
- **THEN** the largest luminance flash area is 10% of the frame

### Requirement: No largest flash area beside a failure or without a flash

The result SHALL give no largest flash area for a kind with a flash failure, for a kind whose largest
area is over the area limit, for any luminance flash where one used the relaxed tier in a reported
frame, also where that use broke a limit, and for a kind without a pixel over the flash limit. A scene
change failure SHALL leave the largest luminance flash area in place. Red flashes that only a reading
of gradual changes finds SHALL NOT enter.

#### Scenario: Three flashes

- **WHEN** the whole frame changes six times within a second and never again
- **THEN** the result gives no largest flash area

#### Scenario: A failure of the same kind

- **WHEN** 24% of the frame flash with seven changes and 30% of the frame do so two seconds later
- **THEN** the rule set fails and gives no largest luminance flash area

#### Scenario: Too many scene changes beside a small flash

- **WHEN** 24% of the frame flash with seven changes, and later the scene changes too often for the
  NHK/JBA guideline
- **THEN** the guideline fails for its scene changes and gives a largest luminance flash area of 24%
  of the frame

#### Scenario: A gentle flash that moves slowly

- **WHEN** a gentle flash on 30% of the frame moves and changes seven times within a second, and 23.6%
  of the frame see all of its changes
- **THEN** the NHK/JBA guideline passes with the warning of the relaxed tier for 30% of the frame, and
  gives no largest luminance flash area

#### Scenario: A time range after a moving flash broke the tier

- **WHEN** a gentle flash that moves changes too often for the relaxed tier before a time range, and in
  the first frame of the range seven of its changes are within the last second
- **THEN** the range passes with the warning of a possible flash on a moving object, and gives neither
  the warning of the relaxed tier nor a largest luminance flash area

### Requirement: A failure gives its highest count

The transition count of a flash failure SHALL be the largest count of its kind at any of its frames:
the most runs within the counting window that more pixels than the area limit allows have, in the
region the area limit is a share of. No verdict SHALL depend on a count above the limit. Refer to ADR
0532 (`docs/adr/0532-a-failure-reports-its-highest-count.md`).

#### Scenario: Four, eight and twelve flashes a second

- **WHEN** the whole frame flashes between black and white 4, 8 or 12 times a second for two seconds
  at 25, 50 or 60 frames per second
- **THEN** the luminance failure of every rule set gives 8, 16 or 24 transitions, and none can be
  higher

#### Scenario: A faster flash on a smaller area

- **WHEN** 20% of the frame flash 10 times a second and 50% flash 5 times a second
- **THEN** the rule sets with an area limit of a quarter of the frame give 10 transitions

#### Scenario: Flashing that speeds up

- **WHEN** the whole frame flashes 4 times a second and goes over into 9 times a second
- **THEN** the one failure gives 18 transitions

### Requirement: A failure says whether its real count can be higher

A flash failure SHALL say that its real count can be higher where a synchronized reading of red
flashes counted as far as it goes, and above 255 runs. For any other flash failure the count SHALL be
the same whether the rule set runs alone or with others and whether frames come in batches. For scene
changes and for flashes that move, the count SHALL be one more than the limit, and SHALL be given as
one that can be higher.

#### Scenario: Five scene changes a second

- **WHEN** the whole picture changes at five cuts within a second
- **THEN** the NHK/JBA guideline gives 4 scene changes and says that the real count can be higher

### Requirement: A flash within the area limit that is large in the view draws a warning

A rule set whose area limit is a share of the whole frame SHALL warn of the frames whose flash area is
within that limit and covers more than 0.006 sr of the view, for luminance and for red flashes. Such
frames at most a second apart SHALL make one warning with the largest area among them, unless a flash
failure or a relaxed tier warning lies between. The verdict SHALL NOT change. Refer to ADR 0533
(`docs/adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md`).

#### Scenario: A tenth of the frame

- **WHEN** 10% of a 16:9 frame flash between black and white five times a second
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline pass and warn of it

#### Scenario: Flashing that goes on within a second

- **WHEN** 10% of the frame flash for a while, and again so that the count is over the limit exactly
  one second after it was last over it
- **THEN** each of these rule sets gives one warning from the first to the last of these frames

### Requirement: The solid angle takes the stated screen or the nearest usual one

The solid angle SHALL be the area on the screen over the square of the viewing distance: the stated
screen and distance, or by default a display of 1920 by 1080 CSS pixels that the video fills as far as
its shape allows, seen from 3 picture heights. For a stated range the distance SHALL be the nearest.
At a stated size shown at, that size SHALL be seen from the default distance in CSS pixels.

#### Scenario: The television of the quarter

- **WHEN** the same video is checked for a 4:3 screen of 20 inches at 7 picture heights
- **THEN** the four rule sets pass without this warning

#### Scenario: A range of distances

- **WHEN** a flash covers more than 0.006 sr from the nearest distance of a stated range and less from
  the farthest
- **THEN** the four rule sets warn as they do from the nearest distance alone

#### Scenario: Both sides of the limit

- **WHEN** 437 of the 14,400 pixels of a 160 by 90 frame flash, and in another video 438 do
- **THEN** the first draws no warning and the second draws it

### Requirement: No warning of a large flash beside a stronger finding

A warning of a flash that is large in the view SHALL be left out when its frames overlap or touch a
flash failure or a warning of the relaxed tier, and when they overlap one of another display or of the
fields of the same file. In a time range, a use of the relaxed tier that broke its limit outside the
range SHALL leave it out too. A rule set that measures a window SHALL NOT give it.

#### Scenario: Flashing that also fails

- **WHEN** 10% of the frame flash, and within the same second 30% do
- **THEN** the rule set fails and does not warn of the smaller area just before the failure

#### Scenario: Over the area limit on one display only

- **WHEN** a flash of a file measured on two displays fails on one and is large in the view within the
  area limit on the other
- **THEN** the rule set fails and does not warn of the large flash at that time

#### Scenario: A failure that a range leaves out

- **WHEN** 30% of the frame flash too fast for the relaxed tier, and a range begins after the failure
- **THEN** the NHK/JBA guideline passes the range without a warning of a flash within the area limit

#### Scenario: A rule set that measures a window

- **WHEN** 10% of the frame flash five times a second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal give no such warning

### Requirement: A flash that moves is held against the relaxed tier

Where a rule set has a relaxed tier, a row of more changes than the transition limit SHALL be a failure of the count
over the whole frame only when any of these holds:

- the row has more changes within one second than the tier allows
- a change that leads to it is too strong for the tier on pixels over the area limit
- an unbroken span of such rows lasts too long for the tier
- a red transition within the second lies in a cell of a change that leads to the row

See ADR 0600.

#### Scenario: Batches

- **WHEN** a moving flash is analysed in batches and frame by frame
- **THEN** both give the same failures and warnings

### Requirement: Strength and red are read where the moving flash is

The strength and the red of a change SHALL be read in its pieces of touching cells that lie on the change before or
after it in a row, or in a cell beside it, in place or where the object has moved to. See ADR 0600.

#### Scenario: A light that comes on elsewhere

- **WHEN** a gentle flash moves, and another part of the frame turns white or red once at the same moment as one of its
  changes
- **THEN** that part does not refuse the relaxed tier

#### Scenario: A red lamp on the moving object

- **WHEN** an object over 30% of the frame flashes gently while it moves, and a small lamp beside it moves along and
  turns red at the same moments
- **THEN** the rule set fails for a flash that moves

### Requirement: A moving flash that breaks the tier names the limit that applies

A failure of a flash that moves under a relaxed tier SHALL name the clause of the tier. Its transitions SHALL be those
that break the limit of the tier when it breaks that limit alone, and those that break the transition limit otherwise.

#### Scenario: Two limits broken in one span

- **WHEN** a gentle flash that moves has more than ten changes a second and lasts longer than 2 seconds
- **THEN** the NHK/JBA guideline has one failure, for more than six changes

### Requirement: A moving flash within the tier draws the warning of the tier

Each unbroken span of rows of a flash that moves over the transition limit SHALL draw the warning of the relaxed tier
when no frame of it breaks a limit of the tier. The warning SHALL be left out where one for single pixels covers it, and
joined with one that overlaps it. A span of either count in which a frame breaks a limit SHALL remove every warning
that overlaps it. See ADR 0600.

#### Scenario: A gentle flash that stands still

- **WHEN** a flash that uses the tier stands still, so that both counts find it
- **THEN** the result has one warning, with the area and the bounds of the pixels over the limit

#### Scenario: A flash that stands still and then moves for too long

- **WHEN** a gentle flash stands still for 1.5 seconds and then goes on for 1.4 seconds while it moves
- **THEN** the rule set fails for a flash that moves and the result has no warning

### Requirement: A red flash that moves is counted over the whole frame

Every rule set SHALL also link the sampled red transitions of the whole frame, by the steps that link the luminance
transitions and within the area, window and transition limits of its red flash rule. A change to a saturated red SHALL be
one direction and a change away from it the other. A row over the limit SHALL be a failure for red flashes with the
clause of that rule. This is an interpretation, recorded in ADR 0601.

#### Scenario: A red patch that flashes and moves

- **WHEN** a patch over 300 of 1,000 columns changes seven times between sRGB (255, 0, 0) and the grey (127, 127, 127), at
  every second frame at 30 frames per second, and moves 30 columns a frame
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail for a red flash with an area of 30% of the
  frame
- **AND** with six changes they pass

#### Scenario: A quarter of the frame

- **WHEN** the patch goes on for eleven changes and covers 250 of the 1,000 columns
- **THEN** the four rule sets pass, and with 251 columns they fail

#### Scenario: A red object that slides

- **WHEN** the patch moves and stays red
- **THEN** the four rule sets pass

#### Scenario: Red areas lit in turn

- **WHEN** areas over 30% of the frame turn red one after the other and each shares no more than half of its area with the
  last
- **THEN** the four rule sets pass

### Requirement: Red flashes that move are counted apart

The count of red flashes that move SHALL be apart from the count of luminance flashes that move, and apart for each red
test. No relaxed tier SHALL allow it more changes. See ADR 0601.

#### Scenario: A red of BT.709 primaries alone

- **WHEN** content in BT.2020 primaries shows the patch in a red whose share is 0.8 or more in BT.709 primaries alone
- **THEN** the four rule sets fail for a red flash

### Requirement: Frames offered after the analysis has released its state or started a replay are refused

Once a caller ends the first reading of the video through a buffer release or a post-feed replay
entry point, the analysis core SHALL refuse any frame offered afterwards with
`Pass1BuffersReleased`, classified as not about the video's content. Empty feeds and continued
replay and finishing SHALL remain allowed.

#### Scenario: Frame offered after the first reading of the video ends or its buffers are released

- **WHEN** a caller ends the first reading of the video through a buffer release or a post-feed
  replay entry point and then offers another frame
- **THEN** the offer and feed return `Pass1BuffersReleased`, classified as not about the video's
  content, instead of continuing with emptied flash or deferred red-share state

#### Scenario: Empty feed after the first reading of the video ends

- **WHEN** a caller invokes `feed` with a source that offers no frames after the first reading of
  the video ended
- **THEN** the empty feed succeeds and changes nothing

#### Scenario: Empty feed with end-of-feed release armed

- **WHEN** a caller arms `release_flash_on_feed_end` and invokes `feed` with a source that offers
  no frames
- **THEN** the armed flag is cleared without releasing analysis buffers, and a subsequent feed
  still analyses frames normally

#### Scenario: Replay and finishing continue after release

- **WHEN** a caller releases buffers or starts replay, and then completes replay and calls
  `finish`
- **THEN** replay and `finish` succeed and produce the same analysis as without early release
