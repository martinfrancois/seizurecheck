# Spec Delta

## MODIFIED Requirements

### Requirement: Rule sets with equal limits share their work

The analysis core SHALL measure luminance and the saturated-red flag once per photometric model.
It SHALL find luminance transitions once per photometric model, critical difference and
lookback, and red transitions once per photometric model, chromaticity distance and lookback.
It SHALL count once per such detection, transition limit, merge interval and admission rule, in
rings for the highest limit asked there. A relaxed tier and scene changes are not shared.
ADRs 0054 and 0123 record this.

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
- **THEN** one photometry stage runs, and per kind of flash two detection stages and three
  counting stages: WCAG 2.3.1 finds the same transitions as ITU-R BT.1702-3 and counts apart,
  and the Trace Center 2024 proposal has a critical difference and a chromaticity distance of
  its own

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video at 30 frames per second is analysed against the five rule sets other than the
  NHK/JBA guideline
- **THEN** two photometry stages run, and per kind of flash three detection stages and four
  counting stages

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content at 30 frames per second is analysed against the five rule sets other
  than the NHK/JBA guideline
- **THEN** one photometry stage runs, three detection stages of luminance transitions, one per
  contrast rule for bright states, and four counting stages
- **AND** two detection stages of red transitions and three counting stages

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on SDR content

- **WHEN** sRGB content or SDR video is analysed against ITU-R BT.1702-3 and the NHK/JBA
  guideline
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, and one detection stage and one counting stage for red transitions

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on HDR content

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline, in
  either order
- **THEN** one photometry stage runs, one detection stage and one counting stage for luminance
  transitions, because the two have the same critical difference for HDR content and the same
  transition limit, and one detection stage and one counting stage for red transitions

#### Scenario: The NHK/JBA guideline next to the five others

- **WHEN** content at 30 frames per second is analysed against all six rule sets
- **THEN** on sRGB content and SDR video the NHK/JBA guideline adds one detection stage and one
  counting stage for luminance transitions to the stages of the five others, on PQ and HLG
  content no stage, and on any content no stage for photometry or for red transitions

## ADDED Requirements

### Requirement: A stage with a merge interval counts through one without until frames come close

A counting stage with a merge interval and an admission rule that decides each frame as it
arrives SHALL count through the stage that is the same without a merge interval, until the first
frame that has an earlier frame within its merge interval, and on its own from that frame on.
This is recorded in ADR 0123.

#### Scenario: Frames within the merge interval of ISO 9241-391

- **WHEN** sRGB content is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391, and a frame
  comes 15 ms after the frame before
- **THEN** from that frame on, per kind of flash two counting stages run
- **AND** each of the three rule sets gets the result it gets when analysed alone

#### Scenario: Frames just outside the merge interval of ISO 9241-391

- **WHEN** sRGB content is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391, with frames
  16 ms apart
- **THEN** per kind of flash one counting stage runs
