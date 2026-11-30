## MODIFIED Requirements

### Requirement: Rule sets with equal limits share their work

The core MUST share photometry by model and detection by model, threshold and transition
reading. Counting stages with equal limits and admission share their work (ADRs 0054 and 0123).
WCAG's two counts of synchronized red excursions also depend on coarse support and the viewing
window (ADRs 0280 and 0291).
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
  Red uses four detection and five counting stages.

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video at 30 frames per second is analysed against the five rule sets other than the
  NHK/JBA guideline
- **THEN** two photometry stages run. Luminance uses four detection and four counting stages.
  Red uses five detection and six counting stages.

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content at 30 frames per second is analysed against the five rule sets other
  than the NHK/JBA guideline
- **THEN** one photometry stage runs. Luminance uses four detection and four counting stages.
  Red uses four detection and five counting stages.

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
