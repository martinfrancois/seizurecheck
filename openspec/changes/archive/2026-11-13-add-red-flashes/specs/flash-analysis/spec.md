# Spec Delta

## ADDED Requirements

### Requirement: A red transition is a change between a saturated red and a far colour

A pixel SHALL have a red transition at a frame when exactly one of its colours at that frame and
at an earlier sample inside the lookback is a saturated red, and the two are further apart on
the CIE 1976 u'v' diagram than the rule set's chromaticity distance. The lookback SHALL be the
one of luminance transitions. The newest such sample decides the direction, into red or out of
red. This is an interpretation, recorded in ADR 0048.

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
- **THEN** the frame with (25, 134, 134) has a red transition, because the red primary is 33.3 ms
  back
- **AND** the same frames at 30 frames per second have none, because the red primary is 66.7 ms
  back

#### Scenario: Red chroma in 4:2:0 video

- **WHEN** the two upper chroma samples of a four by four frame of 4:2:0 BT.709 video change
  seven times within one second between grey and a red, with a luma of 60 under the left sample
  and of 180 under the right one, where the colour is a saturated red only with the luma of 60
- **THEN** exactly the four pixels under the left sample have red transitions, a quarter of the
  frame, and the rule sets pass
- **AND** with a luma of 60 at one pixel under the right sample, five pixels have them and the
  rule sets fail with a red flash area of 5 pixels

### Requirement: Black is far from every colour

A colour without any light has no place on the CIE 1976 u'v' diagram and SHALL be further from
every colour than any chromaticity distance, so that a change between a saturated red and black
is a red transition. The darkest colour that has light SHALL be measured on the diagram. This is
an interpretation, recorded in ADR 0048.

#### Scenario: A weak saturated red against black

- **WHEN** a frame of 8-bit sRGB content flashes between (139, 50, 50), a saturated red of
  16.00 cd/m2, and black
- **THEN** each change is a red transition and none is a luminance transition

#### Scenario: The same red against the darkest grey

- **WHEN** the frame flashes between (139, 50, 50) and (1, 1, 1), which has the chromaticity of
  white, 0.1487 away
- **THEN** no change is a red transition

### Requirement: A result says when it counted red against black

A result SHALL list the interpretation `red-against-black-counts` exactly when at least one
pixel of the video had a red transition against a colour without light, whether or not the
verdict depends on those transitions. This is recorded in ADR 0069.

#### Scenario: A red flash against black

- **WHEN** a frame flashes between (139, 50, 50) and black
- **THEN** the result lists `red-against-black-counts`

#### Scenario: A red flash that never meets black

- **WHEN** a frame flashes between the red primary and grey 127
- **THEN** the result does not list `red-against-black-counts`

### Requirement: Chromaticity distances are compared as squared integers

The distance between two colours SHALL be compared with a rule set's chromaticity distance as a
squared distance in square units of 1/65,536, by cross-multiplication in integers. For a
distance of 0.2 the limit is 2^32 / 25 = 171,798,691.84 square units, which no two points have,
so "more than 0.2" and "0.2 or more" select the same pairs of colours. This is recorded in
ADR 0068.

#### Scenario: The nearest squared distances on both sides of 0.2

- **WHEN** two colours are 171,798,692 square units apart
- **THEN** they are more than 0.2 apart
- **AND** two colours that are 171,798,688 square units apart are not, and no squared distance
  between the two is a sum of two squares

#### Scenario: A limit that two points can be apart by

- **WHEN** two colours are exactly 16,384 units apart, 0.25
- **THEN** they are far enough under a distance of "0.25 or more" and not under "more than 0.25"

### Requirement: Red flashes are counted apart from luminance flashes

Red transitions and luminance transitions SHALL each form their own runs and be counted on their
own, against the same transition limit, in the same half-open second, with the same merge
interval and the same area limit. The transitions of the two kinds SHALL never add up to one
count. This is an interpretation, recorded in ADR 0048.

#### Scenario: A red flash without a luminance change

- **WHEN** a frame flashes seven times within one second between grey 127, 42.45 cd/m2, and the
  red primary, 42.52 cd/m2
- **THEN** every rule set fails with red flash failures only

#### Scenario: A luminance flash without red

- **WHEN** a frame flashes seven times within one second between black and white
- **THEN** every rule set fails with luminance flash failures only

#### Scenario: Both at once

- **WHEN** a frame flashes seven times within one second between black and the red primary, or
  between white and the red primary
- **THEN** every rule set fails with a luminance flash failure and a red flash failure

#### Scenario: Three flashes of each kind within one second

- **WHEN** a grey frame has three flashes to white and three flashes to the red primary within
  one second
- **THEN** every rule set passes, with six transitions of each kind
- **AND** a fourth flash to red fails for red alone, and a fourth flash to white for luminance
  alone

#### Scenario: Transitions in one direction only

- **WHEN** a pixel repeats (25, 134, 134), the red primary and (204, 78, 78), so that every
  change into red is a red transition and no change out of red is one
- **THEN** the transitions form one run and the rule sets pass

### Requirement: Failures of both kinds are listed in the order they began

A failure SHALL name its kind, luminance flash or red flash, and the clause of that kind. A
result SHALL list the failures of both kinds in the order of their first frames, and a luminance
flash before a red flash that begins at the same frame.

#### Scenario: Failures of both kinds in one video

- **WHEN** a video has a luminance flash failure from frame 8, a red flash failure from frame 48,
  and failures of both kinds from frame 88
- **THEN** the result lists them in that order, with the luminance flash failure of frame 88
  before the red one

#### Scenario: What a red failure holds

- **WHEN** 8 of the 30 pixels of a 6 by 5 frame change between grey 127 and the red primary at
  each of the frames 2 to 8 of a video at 30 frames per second
- **THEN** each rule set has one red flash failure from frame 8 to frame 31, with the clause of
  its red rule, 7 transitions and an area of 8 of 30 pixels

### Requirement: A rule set says what its red rule rests on

Every rule set SHALL carry, with its red flash rule, a note with the id
`red-distance-has-thin-evidence`, one sentence for a report and the path of the decision record,
which says that the chromaticity distance of 0.2 rests on thin evidence. This is recorded in
ADR 0016 and ADR 0069.

#### Scenario: The note of a rule set

- **WHEN** a caller reads the red flash rule of ITU-R BT.1702-3, Ofcom or ISO 9241-391
- **THEN** it finds the note, whose sentence names 0.2 and thin evidence and whose record is
  ADR 0016

## MODIFIED Requirements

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

### Requirement: Results are identical on every platform

Every comparison that decides a verdict SHALL use integers: luminance in units of 1/65,536 cd/m2,
chromaticity in units of 1/65,536 on the CIE 1976 u'v' diagram, areas in pixels, time as products
of timestamps and the time base. A test SHALL pin, per rule set, a SHA3-256 digest of the
verdicts, failures and interpretations on the 138 Trace Center test videos for the broadcast
standards, next to the rule set's analysis version. This is recorded in ADR 0053 and ADR 0032.

#### Scenario: A result changes

- **WHEN** a change alters any verdict, failure or interpretation on those videos
- **THEN** the digest test fails until the analysis version of the rule set is raised and the new
  digest is pinned with it
