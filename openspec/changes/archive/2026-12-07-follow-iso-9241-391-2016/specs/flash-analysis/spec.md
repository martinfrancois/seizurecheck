## MODIFIED Requirements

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

### Requirement: Extended flashing draws a warning

Under ITU-R BT.1702-3 (Annex 1, Guideline 1), Ofcom (issue of 18 July 2017, Annex 1, paragraph 2)
and ISO 9241-391:2016 (5.2.4) the analysis SHALL warn of extended flashing when the frames
near the limit last at least 4 s of a five-second span. A frame is near the limit when its pixels
with four or more runs in the last second exceed the rule set's area limit. The texts give no
number, so this measure is an interpretation, see ADR 0051. The warning SHALL NOT change the
verdict.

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
