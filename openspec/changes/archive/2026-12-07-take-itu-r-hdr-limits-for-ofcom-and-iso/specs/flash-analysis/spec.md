## MODIFIED Requirements

### Requirement: One pass gives a result per selected rule set

The analysis core SHALL take the frames of one video in presentation order and return one result
per selected rule set, in selection order. A result SHALL hold the rule set with its
analysis version and provisional flag, the verdict, the failures, the warnings, any pattern
result, the photometric model, the interpretations relied on and any window. A verdict SHALL
fail exactly when it has a failure or pattern failure. The analysis SHALL also return its
viewing condition and colour description.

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

### Requirement: Rule sets with equal limits share their work

The core MUST share photometry by model and detection by model, threshold and transition
reading. Counting stages with equal limits and admission share their work (ADRs 0054 and 0123).
The two counts of synchronized red excursions also depend on the admission, the area limit as a
share of the frame and the merge interval (ADRs 0280, 0291 and 0325).
Relaxed tiers and scene changes have individual state.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, one of each under each reading, and three detection stages and five counting
  stages for red transitions

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** two photometry stages run, four detection stages and four counting stages for luminance
  transitions, two of each under each reading, and six detection stages and eight counting stages
  for red transitions

#### Scenario: sRGB content under five rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against the five rule sets other than
  the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses three detection and four counting stages.
  Red uses four detection and nine counting stages.

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video at 30 frames per second is analysed against the five rule sets other than the
  NHK/JBA guideline
- **THEN** two photometry stages run. Luminance uses five detection and six counting stages.
  Red uses seven detection and twelve counting stages.

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content at 30 frames per second is analysed against the five rule sets other
  than the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses four detection and four counting stages:
  ITU-R BT.1702-3, Ofcom and ISO 9241-391 have one critical difference for HDR content and share
  one of each under each reading, and WCAG 2.3.1 and the Trace Center 2024 proposal have one of
  each. Red uses four detection and nine counting stages.

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on SDR content

- **WHEN** sRGB content or SDR video is analysed against ITU-R BT.1702-3 and the NHK/JBA
  guideline
- **THEN** one photometry stage runs, four detection stages and four counting stages for
  luminance transitions, NHK/JBA scene changes reading its detection within 66 ms, and three
  detection stages and three counting stages for red transitions

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on HDR content

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline, in
  either order, and a pixel of the first frame goes above 200 cd/m2
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, one of each under each reading, because the two have the same critical difference
  for HDR content and the same transition limit, and NHK/JBA scene changes read the detection
  within 66 ms; and three detection stages and three counting stages for red transitions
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
