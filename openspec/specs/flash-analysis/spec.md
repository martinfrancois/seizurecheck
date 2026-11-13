# flash-analysis Specification

## Purpose
How the analysis core turns the frames of one video into a verdict per rule set for luminance
flashes: transition detection, counting, the flash area, failures, and the input it refuses. The
limits themselves belong to the capability of each standard.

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

The analysis core SHALL measure luminance once per photometric model, find transitions once per
photometric model, critical difference and lookback, and count once per such detection, transition
limit, merge interval and admission rule. This is recorded in ADR 0054.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** one luminance stage, one detection stage and two counting stages run

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** two luminance stages, two detection stages and three counting stages run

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
areas in pixels, time as products of timestamps and the time base. A test SHALL pin, per rule
set, a SHA3-256 digest of the verdicts, failures and interpretations on the 90 Trace Center test
videos for luminance flashes under the broadcast standards, next to the rule set's analysis
version. This is recorded in ADR 0053 and ADR 0032.

#### Scenario: A result changes

- **WHEN** a change alters any verdict, failure or interpretation on those videos
- **THEN** the digest test fails until the analysis version of the rule set is raised and the new
  digest is pinned with it
