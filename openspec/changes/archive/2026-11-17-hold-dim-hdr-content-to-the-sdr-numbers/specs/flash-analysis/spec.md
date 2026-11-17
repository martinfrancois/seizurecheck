## MODIFIED Requirements

### Requirement: Rule sets with equal limits share their work

The analysis core SHALL measure luminance and the saturated-red flag once per photometric model.
It SHALL find luminance transitions once per photometric model, critical difference and
lookback, and red transitions once per photometric model, chromaticity distance and lookback.
It SHALL count once per such detection, transition limit, merge interval and admission rule, in
rings for the highest limit asked there. A relaxed tier and scene changes are not shared.
ADRs 0054 and 0123 record this. The stages that measure PQ and HLG content with the numbers of
the NHK/JBA guideline for SDR content SHALL stop once a pixel goes above 200 cd/m2, as ADR 0211
records.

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
