# Spec Delta

## ADDED Requirements

### Requirement: A failure names the limit it breaks

A failure SHALL name the limit of its clause that the video breaks: the flash limit, one of the
three limits of a relaxed tier (flashes, strength or duration), or the limit on scene changes. A
failure for the duration of a relaxed tier SHALL also hold the position and timestamp of the two
transitions the duration runs between. A rule set without a relaxed tier and without a rule for
scene changes SHALL have failures for the flash limit only. This is recorded in ADR 0087.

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

Where a rule set has a relaxed tier, a luminance flash area over the area limit SHALL be no
failure by itself. The rule set SHALL fail at a frame when the flash area is over the area limit
and one of the tier's limits is broken there, each limit with unbroken spans of frames of its
own. Red flashes SHALL be held against the flash limit as under every other rule set. This is
recorded in ADR 0050 and ADR 0086.

#### Scenario: Two limits of the tier broken at once

- **WHEN** flashing breaks the strength limit from frame 8 and the limit on flashes from frame 12
- **THEN** the result has one failure for each limit, in the order they began

#### Scenario: A red flash under a rule set with a tier

- **WHEN** a frame has seven red transitions within one second under the NHK/JBA guideline
- **THEN** the rule set fails for the flash limit of its red rule

### Requirement: A pass through a relaxed tier draws a warning

A result SHALL list its warnings in the order they began. A warning never changes the verdict. An
unbroken span of frames at which the flash area is over the area limit of a rule set with a
relaxed tier SHALL draw one warning when no frame of the span breaks a limit of the tier, and
none when any does. A result SHALL list the interpretation `relaxed-tier-above-three-flashes`
exactly when the flash area was over the area limit at some frame. This is recorded in ADR 0087.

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
for the content, SDR or HDR. The strength of a transition is the change from the earlier
luminance it is measured against inside the lookback. The frame SHALL be a scene change when
those pixels reach the rule's share of the frame. This is recorded in ADR 0050.

#### Scenario: A change that takes two frames

- **WHEN** the whole frame of a video at 60 frames per second rises from black over 25.49 cd/m2
  to 42.45 cd/m2 in two frames
- **THEN** the second frame is a scene change, because black is 33.3 ms back
- **AND** at 30 frames per second it is none, because black is 66.7 ms back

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

## MODIFIED Requirements

### Requirement: One pass gives a result per selected rule set

The analysis core SHALL take the frames of one video in presentation order and return one result
per selected rule set, in the order they were selected. A result SHALL hold the rule set with its
analysis version and provisional flag, the verdict, the failures, the warnings, the photometric
model, the interpretations relied on, and the rule set's window if any. A verdict SHALL be a fail
exactly when there is a failure. The analysis SHALL also return its viewing condition and colour
description.

#### Scenario: Results in the order of selection

- **WHEN** a video is analysed against ISO 9241-391 and ITU-R BT.1702-3, selected in that order
- **THEN** the analysis returns the result of ISO 9241-391 first and the one of ITU-R BT.1702-3
  second

#### Scenario: A still video

- **WHEN** every frame of a video shows the same picture
- **THEN** every selected rule set passes with no failure and no warning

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
  the Ofcom table model, where the same frames tagged as PQ fail ITU-R BT.1702-3, WCAG 2.3.1 and
  the Trace Center 2024 proposal

### Requirement: A rule set gets the same result alone and together with others

A rule set SHALL get the same result when it is selected alone as when it is selected together
with other rule sets that share work with it.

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

### Requirement: Rule sets with equal limits share their work

The analysis core SHALL measure luminance and the saturated-red flag once per photometric model.
It SHALL find luminance transitions once per photometric model, critical difference and
lookback, and red transitions once per photometric model, chromaticity distance and lookback.
It SHALL count once per such detection, transition limit, transition limit of a relaxed tier,
merge interval and admission rule. A relaxed tier and scene changes are not shared. This is
recorded in ADR 0054.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** one photometry stage runs, and per kind of flash one detection stage and two counting
  stages

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** two photometry stages run, and per kind of flash two detection stages and three
  counting stages

#### Scenario: sRGB content under five rule sets

- **WHEN** sRGB content is analysed against the five rule sets other than the NHK/JBA guideline
- **THEN** one photometry stage runs, and per kind of flash two detection stages and four
  counting stages: WCAG 2.3.1 finds the same transitions as ITU-R BT.1702-3 and counts apart,
  and the Trace Center 2024 proposal has a critical difference and a chromaticity distance of
  its own

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video is analysed against the five rule sets other than the NHK/JBA guideline
- **THEN** two photometry stages run, and per kind of flash three detection stages and five
  counting stages

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content is analysed against the five rule sets other than the NHK/JBA
  guideline
- **THEN** one photometry stage runs, three detection stages of luminance transitions, one per
  contrast rule for bright states, and five counting stages
- **AND** two detection stages of red transitions and four counting stages

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on SDR content

- **WHEN** sRGB content or SDR video is analysed against ITU-R BT.1702-3 and the NHK/JBA
  guideline
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, and one detection stage and one counting stage for red transitions

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on HDR content

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline
- **THEN** one photometry stage runs, one detection stage and two counting stages for luminance
  transitions, because the two have the same critical difference for HDR content, and one
  detection stage and one counting stage for red transitions

#### Scenario: The NHK/JBA guideline next to the five others

- **WHEN** content is analysed against all six rule sets
- **THEN** the NHK/JBA guideline adds one counting stage for luminance transitions to the stages
  of the five others, on sRGB content and SDR video one detection stage for them too, and no
  stage for photometry or for red transitions

### Requirement: Results are identical on every platform

Every comparison that decides a verdict SHALL use integers: luminance in units of 1/65,536 cd/m2,
chromaticity in units of 1/65,536 on the CIE 1976 u'v' diagram, areas in pixels, window sizes
from whole millimetres or CSS pixels, time as products of timestamps and the time base. A test
SHALL pin, per rule set, a SHA3-256 digest of its verdicts, failures, warnings, windows and
interpretations on the Trace Center test videos of its sets, next to its analysis version. See
ADR 0053 and ADR 0032.

#### Scenario: A result changes

- **WHEN** a change alters any verdict, failure, warning, window or interpretation on those
  videos
- **THEN** the digest test fails until the analysis version of the rule set is raised and the new
  digest is pinned with it

#### Scenario: The videos behind each digest

- **WHEN** the digests are computed
- **THEN** those of ITU-R BT.1702-3, Ofcom and ISO 9241-391 cover 138 videos, the one of
  WCAG 2.3.1 covers 52 and the one of the Trace Center 2024 proposal 176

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
