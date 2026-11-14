# Spec Delta

## MODIFIED Requirements

### Requirement: One pass gives a result per selected rule set

The analysis core SHALL take the frames of one video in presentation order and return one result
per selected rule set, in the order they were selected. A result SHALL hold the rule set with its
analysis version and provisional flag, the verdict, the failures, the photometric model, the
interpretations relied on, and the rule set's window if any. A verdict SHALL be a fail exactly
when there is a failure. The analysis SHALL also return its viewing condition and colour
description.

#### Scenario: Results in the order of selection

- **WHEN** a video is analysed against ISO 9241-391 and ITU-R BT.1702-3, selected in that order
- **THEN** the analysis returns the result of ISO 9241-391 first and the one of ITU-R BT.1702-3
  second

#### Scenario: A still video

- **WHEN** every frame of a video shows the same picture
- **THEN** every selected rule set passes with no failure

#### Scenario: A rule set with a window

- **WHEN** a 1920 by 1080 video is analysed against WCAG 2.3.1 under the default viewing
  condition
- **THEN** the result names a window of 341 by 256 pixels

#### Scenario: The photometric model of each verdict

- **WHEN** SDR video is analysed against the five rule sets
- **THEN** the results of ITU-R BT.1702-3, WCAG 2.3.1 and the Trace Center 2024 proposal name the
  BT.1886 model, and those of Ofcom and ISO 9241-391 the Ofcom table model

#### Scenario: PQ content without colour tags

- **WHEN** a decoder hands over PQ content without tags as SDR video in BT.709 primaries, and the
  10-bit greys 572 and 590 flash, which are 201.49 and 245.06 cd/m2 under PQ
- **THEN** every rule set passes, because on a BT.1886 display the two are 54.09 and 58.80 cd/m2
- **AND** the analysis names the colour description of SDR video and each result the BT.1886 or
  the Ofcom table model, where the same frames tagged as PQ fail ITU-R BT.1702-3, WCAG 2.3.1 and
  the Trace Center 2024 proposal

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

#### Scenario: sRGB content under five rule sets

- **WHEN** sRGB content is analysed against the five rule sets
- **THEN** one photometry stage runs, and per kind of flash two detection stages and four
  counting stages: WCAG 2.3.1 finds the same transitions as ITU-R BT.1702-3 and counts apart,
  and the Trace Center 2024 proposal has a critical difference and a chromaticity distance of
  its own

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video is analysed against the five rule sets
- **THEN** two photometry stages run, and per kind of flash three detection stages and five
  counting stages

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content is analysed against the five rule sets
- **THEN** one photometry stage runs, three detection stages of luminance transitions, one per
  contrast rule for bright states, and five counting stages
- **AND** two detection stages of red transitions and four counting stages

### Requirement: Input the analysis refuses

The analysis core SHALL refuse a format of 2^32 pixels or more for a rule set that measures
windows. It SHALL refuse a frame whose format differs from the analysis's, whose time base
differs from the first frame's, or whose timestamp is not after the one before, and a refused
frame SHALL change nothing. A video without frames SHALL get no verdict. Every transfer function
of a colour description has a photometric model, so no content is refused for its transfer
function.

#### Scenario: PQ content

- **WHEN** an analysis is set up for content with the PQ or the HLG transfer function
- **THEN** it is set up, and every selected rule set gets a verdict

#### Scenario: A timestamp that does not rise

- **WHEN** a frame has the timestamp of the frame before
- **THEN** the frame is refused, and the analysis goes on with the next valid frame

#### Scenario: No frames

- **WHEN** an analysis ends before any frame was given
- **THEN** it returns an error and no verdict

#### Scenario: A frame of 65,536 by 65,536 pixels

- **WHEN** an analysis against WCAG 2.3.1 or the Trace Center 2024 proposal is set up for frames
  of 65,536 by 65,536 pixels
- **THEN** it is refused as too large

## ADDED Requirements

### Requirement: HDR content uses the HDR critical difference of each rule set

Each rule set SHALL hold one critical difference for SDR content and one for PQ and HLG content.
The analysis core SHALL detect the luminance transitions of PQ and HLG content with the second
one, and of sRGB content and SDR video with the first.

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

### Requirement: A red flash of HDR content is measured in the content's own primaries

For PQ and HLG content, under every rule set, the red share and the chromaticity of a red
transition SHALL come from the linear light in the content's own primaries, as for SDR content.
Under HLG that is the scene light, before the system gamma. This is an interpretation, recorded
in ADR 0048 and ADR 0090.

#### Scenario: PQ in BT.2020 primaries, both sides of a distance of 0.2

- **WHEN** 10-bit PQ content flashes between the saturated red (600, 300, 300) and (554, 468,
  184), 0.2000002 away on the u'v' diagram, within 9 cd/m2 of the red
- **THEN** every rule set fails for red flashes only, and with (554, 460, 408), 0.1999995 away,
  every rule set passes

#### Scenario: The same code values in BT.709 primaries

- **WHEN** the same video is tagged with BT.709 primaries, where the two colours are 0.149 apart
- **THEN** no rule set has a failure

#### Scenario: HLG red against a grey of the same luminance

- **WHEN** 10-bit HLG content flashes between the saturated red (800, 400, 400), 100.44 cd/m2,
  and grey 616, 100.29 cd/m2
- **THEN** every rule set fails for red flashes only
