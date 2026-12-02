## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Rule sets with equal limits share their work

The core MUST share photometry by model and detection by model, threshold and transition
reading. Counting stages with equal limits and admission share their work (ADRs 0054 and 0123).
The two counts of synchronized red excursions also depend on the admission, the area limit as a
share of the frame and the merge interval (ADRs 0280, 0291 and 0325).
Relaxed tiers and scene changes have individual state.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** one photometry stage runs, one detection stage and one counting stage for luminance
  transitions, and three detection stages and five counting stages for red transitions

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** two photometry stages run, two detection stages and two counting stages for luminance
  transitions, and six detection stages and eight counting stages for red transitions

#### Scenario: sRGB content under five rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against the five rule sets other than
  the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses two detection and three counting stages.
  Red uses four detection and nine counting stages.

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video at 30 frames per second is analysed against the five rule sets other than the
  NHK/JBA guideline
- **THEN** two photometry stages run. Luminance uses three detection and four counting stages.
  Red uses seven detection and twelve counting stages.

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content at 30 frames per second is analysed against the five rule sets other
  than the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses four detection and four counting stages.
  Red uses four detection and nine counting stages.

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on SDR content

- **WHEN** sRGB content or SDR video is analysed against ITU-R BT.1702-3 and the NHK/JBA
  guideline
- **THEN** one photometry stage runs, three detection stages and two counting stages for
  luminance transitions, one of the detection stages for NHK/JBA scene changes, and three
  detection stages and three counting stages for red transitions

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on HDR content

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline, in
  either order, and a pixel of the first frame goes above 200 cd/m2
- **THEN** one photometry stage runs, two detection stages and one counting stage for luminance
  transitions, because the two have the same critical difference for HDR content and the same
  transition limit and NHK/JBA detects its scene changes apart, and three detection stages and
  three counting stages for red transitions
- **AND** until a pixel goes above 200 cd/m2, the NHK/JBA guideline adds two detection stages and
  one counting stage for luminance transitions with its numbers for SDR content

#### Scenario: The NHK/JBA guideline next to the five others

- **WHEN** content at 30 frames per second is analysed against all six rule sets
- **THEN** on sRGB content and SDR video the NHK/JBA guideline adds two detection stages and one
  counting stage for luminance transitions to the stages of the five others, on PQ and HLG
  content one detection stage once a pixel went above 200 cd/m2, and on any content no stage for
  photometry or for red transitions

### Requirement: A stage with a merge interval counts through one without until frames come close

A counting stage with a merge interval and an admission rule that decides each frame as it
arrives SHALL count through the stage that is the same without a merge interval, until the first
frame that has an earlier frame within its merge interval, and on its own from that frame on.
This is recorded in ADR 0123. The counts of gradual red changes count apart from the first frame.

#### Scenario: Frames within the merge interval of ISO 9241-391

- **WHEN** sRGB content is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391, and a frame
  comes 15 ms after the frame before
- **THEN** from that frame on, two counting stages run for luminance transitions, and two for
  sampled red transitions beside the four counts of gradual red changes
- **AND** each of the three rule sets gets the result it gets when analysed alone

#### Scenario: Frames just outside the merge interval of ISO 9241-391

- **WHEN** sRGB content is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391, with frames
  16 ms apart
- **THEN** one counting stage runs for luminance transitions, and one for sampled red transitions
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
- **THEN** every change is a transition and the three rule sets fail

#### Scenario: A rise over two frames at 10 frames per second

- **WHEN** a pixel at 10 frames per second rises by the critical difference over two frames, the
  second 100 ms after the first, and by less in each of them
- **THEN** no frame has a transition under the Trace Center 2024 proposal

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
