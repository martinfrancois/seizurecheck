## RENAMED Requirements

- FROM: `### Requirement: Chromaticity distances are compared as squared integers`
- TO: `### Requirement: Chromaticity distances are compared on exact fractions`

## MODIFIED Requirements

### Requirement: Results are identical on every platform

Every comparison that decides a verdict SHALL use integers: luminance in units of 1/65,536 cd/m2,
chromaticity as exact fractions of integer tristimulus values, areas in pixels, window sizes
from whole millimetres or CSS pixels, time as products of timestamps and the time base. A test
SHALL pin, per rule set, a SHA3-256 digest of its verdicts, failures, warnings, windows and
interpretations on the Trace Center test videos of its sets, next to its analysis version. See
ADR 0053 and ADR 0032.

#### Scenario: A result changes

- **WHEN** a change alters any verdict, failure, warning, window or interpretation on those
  videos
- **THEN** the digest test fails until the analysis version of the rule set is raised and the new
  digest is pinned with it

#### Scenario: The videos behind each digest

- **WHEN** the digests are computed
- **THEN** those of ITU-R BT.1702-3, Ofcom and ISO 9241-391 cover 138 videos, the one of
  WCAG 2.3.1 covers 52 and the one of the Trace Center 2024 proposal 176

### Requirement: Chromaticity distances are compared on exact fractions

The distance between two colours SHALL be compared with a rule set's chromaticity distance on the
exact fractions `u' = 4X / (X + 15Y + 3Z)` and `v' = 9Y / (X + 15Y + 3Z)` of the integer
tristimulus values, squared and cross-multiplied in integers, so that no rounding of u' and v'
decides which side of the limit a pair is on. At exactly the limit, each rule set's own
comparison decides. This is recorded in ADR 0210 and ADR 0068.

#### Scenario: The nearest squared distances on both sides of 0.2

- **WHEN** two points at whole units of 1/65,536 are 9,626 and 8,896 units apart in u' and v',
  171,798,692 square units
- **THEN** they are more than 0.2 apart
- **AND** two points 10,572 and 7,748 units apart, 171,798,688 square units, are not

#### Scenario: A limit that two points can be apart by

- **WHEN** two colours are exactly 16,384 units apart, 0.25
- **THEN** they are far enough under a distance of "0.25 or more" and not under "more than 0.25"

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** 10-bit PQ content in BT.2020 primaries flashes between the saturated red
  (600, 300, 300) and (554, 460, 408), 0.2000082 apart, which u' and v' rounded to 1/65,536
  would put 0.1999995 apart
- **THEN** every rule set fails for red flashes

### Requirement: A red flash of HDR content is measured in the content's own primaries

For PQ and HLG content, under every rule set, the red share and the chromaticity of a red
transition SHALL come from the linear light in the content's own primaries, as for SDR content.
Under HLG that is the scene light, before the system gamma. This is an interpretation, recorded
in ADR 0048 and ADR 0090.

#### Scenario: PQ in BT.2020 primaries, both sides of a distance of 0.2

- **WHEN** 10-bit PQ content flashes between the saturated red (600, 300, 300) and (544, 457,
  311), 0.20000012 away on the u'v' diagram, within 8 cd/m2 of the red
- **THEN** every rule set fails for red flashes only, and with (552, 466, 211), 0.19999989 away,
  every rule set passes

#### Scenario: The same code values in BT.709 primaries

- **WHEN** a video flashing between (600, 300, 300) and (554, 468, 184) is tagged with BT.709 primaries, where the two colours are 0.149 apart
- **THEN** no rule set has a failure

#### Scenario: HLG red against a grey of the same luminance

- **WHEN** 10-bit HLG content flashes between the saturated red (800, 400, 400), 100.44 cd/m2,
  and grey 616, 100.29 cd/m2
- **THEN** every rule set fails for red flashes only
