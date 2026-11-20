## MODIFIED Requirements

### Requirement: Rule sets with equal limits share their work

The core MUST share photometry by model and detection by model, threshold and transition
reading. Counting stages with equal limits and admission share their work (ADRs 0054 and 0123).
WCAG single-channel counts also depend on coarse support and the viewing window (ADR 0280).
Relaxed tiers and scene changes have individual state.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** one photometry stage runs, and per kind of flash one detection stage and one counting
  stage

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** two photometry stages run, and per kind of flash two detection stages and two
  counting stages

#### Scenario: sRGB content under five rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against the five rule sets other than
  the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses three detection and three counting stages.
  Red uses three detection and four counting stages.

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video at 30 frames per second is analysed against the five rule sets other than the
  NHK/JBA guideline
- **THEN** two photometry stages run. Luminance and red each use four detection stages.
  Luminance uses four counting stages and red uses five.

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content at 30 frames per second is analysed against the five rule sets other
  than the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses four detection and four counting stages.
  Red uses three detection and four counting stages.

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on SDR content

- **WHEN** sRGB content or SDR video is analysed against ITU-R BT.1702-3 and the NHK/JBA
  guideline
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, and one detection stage and one counting stage for red transitions

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on HDR content

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline, in
  either order, and a pixel of the first frame goes above 200 cd/m2
- **THEN** one photometry stage runs, one detection stage and one counting stage for luminance
  transitions, because the two have the same critical difference for HDR content and the same
  transition limit, and one detection stage and one counting stage for red transitions
- **AND** until a pixel goes above 200 cd/m2, the NHK/JBA guideline adds one detection stage and
  one counting stage for luminance transitions with its numbers for SDR content

#### Scenario: The NHK/JBA guideline next to the five others

- **WHEN** content at 30 frames per second is analysed against all six rule sets
- **THEN** on sRGB content and SDR video the NHK/JBA guideline adds one detection stage and one
  counting stage for luminance transitions to the stages of the five others, on PQ and HLG
  content no stage once a pixel went above 200 cd/m2, and on any content no stage for
  photometry or for red transitions

### Requirement: A transition reaches the critical difference within 66 ms

On a sampled comparison, a pixel SHALL have a transition when it changes to a new high or
low at least the rule set's critical difference from an earlier sample, with no intervening
sample beyond that extreme. Earlier samples SHALL cover the last 66 ms and the preceding
frame, so timing starts at the first changed frame. WCAG luminance SHALL follow adjacent
extrema under ADR 0235. WCAG also counts synchronized single-channel red excursions under ADR 0280.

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
- **THEN** WCAG fails and the other five rule sets pass, because their duration rule excludes the rises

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
