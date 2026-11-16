## MODIFIED Requirements

### Requirement: A transition reaches the critical difference within 66 ms

A pixel SHALL have a luminance transition at a frame when its luminance differs from the frame
before and is a new high or low at least the rule set's critical difference from an earlier
sample, with no sample between the two on the other side of it. The earlier samples SHALL be the
frames at most 66 ms old and the frame before the oldest of them, so the 66 ms start at the first
frame that shows the change. This is an interpretation, recorded in ADR 0194 and ADR 0071.

#### Scenario: A rise over two frames at 30 frames per second

- **WHEN** a pixel rises by the critical difference over two frames at 24, 25 or 30 frames per
  second, and by less in each of them
- **THEN** the second of those frames has a rising transition, 33.3 to 41.7 ms after the first

#### Scenario: A rise over three frames at 30 frames per second

- **WHEN** a pixel rises by the critical difference over three frames at 24, 25 or 30 frames per
  second, and no part of the rise reaches it within two
- **THEN** no frame has a transition, because the third frame comes 66.7 to 83.3 ms after the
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
- **THEN** no frame has a transition, because the fifth frame comes 80 or 66.7 ms after the first

#### Scenario: Seven frames at 120 frames per second

- **WHEN** a pixel rises by the critical difference over seven frames at 120 frames per second
- **THEN** the seventh of those frames has a rising transition
- **AND** a rise that needs eight frames has one at the eighth, 58.3 ms after the first
- **AND** a rise that needs nine frames, the ninth 66.7 ms after the first, has none

#### Scenario: A rise that takes exactly 66 ms

- **WHEN** a pixel rises by the critical difference over two frames, the second 66 ms after the
  first, and by less in each of them
- **THEN** the second of those frames has a rising transition
- **AND** with the second frame 67 ms after the first, it has none
- **AND** how long the level before the rise was on screen changes neither

#### Scenario: A flicker with one blended frame on each side

- **WHEN** the whole frame of a video at 30 frames per second shows the 8-bit sRGB greys 0, 77,
  110 and 77 in turn, which are 0, 14.84, 31.19 and 14.84 cd/m2
- **THEN** every rule set fails for luminance flashes

#### Scenario: A slow triangle

- **WHEN** the whole frame of a video at 30 frames per second shows the 8-bit sRGB greys 0, 56,
  79, 96, 110, 96, 79 and 56 in turn, 3.75 flashes a second between black and 31.19 cd/m2 whose
  rises and falls take four frames each
- **THEN** every rule set passes, because no two frames of a rise gain 20 cd/m2

#### Scenario: Fades and dissolves

- **WHEN** a video fades between black and white over a fifth of a second or more, or dissolves
  between greys over half a second each without a hold
- **THEN** every rule set without a relaxed tier passes

#### Scenario: Black and white frames at 10 frames per second

- **WHEN** a video at 10 frames per second changes between black and white seven times within
  one second
- **THEN** every change is a transition and the three rule sets fail

#### Scenario: A rise over two frames at 10 frames per second

- **WHEN** a pixel at 10 frames per second rises by the critical difference over two frames, the
  second 100 ms after the first, and by less in each of them
- **THEN** no frame has a transition

#### Scenario: A change after a still picture of two seconds

- **WHEN** a video shows one picture for two seconds and then changes between black and white
  seven times, 100 ms apart
- **THEN** the change that ends the still picture is the first of seven transitions within one
  second, and the three rule sets fail

#### Scenario: A small dip inside a rise

- **WHEN** a pixel rises, dips by less than the critical difference and rises further
- **THEN** the dip does not hide the rise, and the pixel has one run

#### Scenario: A level that holds after a step

- **WHEN** an area steps from black to white at one frame of a video at 60 frames per second and
  stays white, and a second area steps two frames later, 33.3 ms
- **THEN** the first area has no transition in the frame in which the second one steps, and the
  two are not in step under the Trace Center 2024 proposal

### Requirement: A red transition is a change between a saturated red and a far colour

A pixel SHALL have a red transition at a frame when its code values differ from the frame before,
exactly one of its colours at that frame and at an earlier sample is a saturated red, and the two
are as far apart on the CIE 1976 u'v' diagram as the rule set's chromaticity distance asks. The
earlier samples SHALL be those of a luminance transition. The newest such sample decides the
direction. This is an interpretation, recorded in ADR 0048, ADR 0071 and ADR 0194.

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

### Requirement: The Trace Center test videos get their listed verdict

Every Trace Center test video SHALL get the verdict its list states under every rule set its set
applies to, for luminance flashes and for red flashes, apart from expectations that a test lists
one by one with the reason. The reasons SHALL be limited to an error in the media or in the list
that `docs/research/trace-test-media.md` describes.

#### Scenario: Agreement per rule set

- **WHEN** the 334 videos of the seventeen sets are analysed
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 each agree with 131 of 138 lists, WCAG 2.3.1
  with 48 of 52 and the Trace Center 2024 proposal with 166 of 176

#### Scenario: A change over two frames that a list expects to pass

- **WHEN** a video at 30 frames per second whose list expects a pass repeats a rise or a fall
  over two frames, each step just under the critical difference and the two together over it
- **THEN** the rule sets that count more than their limit of such changes fail it, and the test
  lists the expectation as not met, with the qualifying duration of the Trace Center 2024
  proposal as the reason

#### Scenario: The kind of flash

- **WHEN** a video of a set whose list names the kind of flash is analysed
- **THEN** the failures are of the kinds the list names: the videos of the red sets fail for red
  flashes alone, and those of the combined sets for the kinds their lists give
- **AND** eight videos of the combined sets that a test lists one by one also fail for red
  flashes, where their lists pass them for red, because of a red change over two frames

#### Scenario: An expectation that starts to agree

- **WHEN** a verdict that is listed as not met agrees with its list
- **THEN** the test fails until the entry is removed

### Requirement: A scene change is found from the strength of each transition

Where a rule set has a rule for scene changes, the analysis core SHALL count, at every frame as
it arrives, the pixels whose transition at that frame is stronger than the rule's strength limit
for the content, SDR or HDR. The strength of a transition is the change from the earlier
luminance it is measured against, among the earlier samples of a luminance transition. The frame
SHALL be a scene change when those pixels reach the rule's share of the frame. This is recorded
in ADR 0050.

#### Scenario: A change that takes two frames

- **WHEN** the whole frame of a video at 30 frames per second rises from black over 25.49 cd/m2
  to 42.45 cd/m2 in two frames
- **THEN** the second frame is a scene change, because it comes 33.3 ms after the first frame of
  the rise
- **AND** with two frames of 25.49 cd/m2 before the top, the top is none, because it comes
  66.7 ms after the first frame of the rise

## REMOVED Requirements

### Requirement: The frame before is always compared

**Reason**: The frame before is one of the earlier samples of every transition now, whatever the
frame rate, so it needs no rule of its own. Its scenarios moved to the requirement "A transition
reaches the critical difference within 66 ms".

**Migration**: A reader of the JSON report that looks for the interpretation
`consecutive-frames-are-always-compared` finds the reading under `transition-within-66-ms`,
which every verdict lists.
