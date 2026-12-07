## ADDED Requirements

### Requirement: Content in other primaries has a second red test

Content in BT.709 and 525-line BT.601 primaries SHALL have one red test, on its own light.
Content in 625-line BT.601, Display P3, cinema-white P3 and BT.2020 primaries SHALL have a second
one, on the same light in BT.709 primaries, and the flag of a pixel SHALL be that test, which
holds every red of the own test. The light in BT.709 primaries SHALL keep the white of the
content, and a pixel whose red light there is not above zero is not a saturated red. This is
recorded in ADR 0334.

#### Scenario: BT.2020 primaries, both sides of a BT.709 share of 0.8

- **WHEN** the 10-bit narrow-range PQ colour (341, 250, 250) in BT.2020 primaries is measured,
  whose red share is 0.6754 in its own primaries and 0.8014 in BT.709 primaries
- **THEN** it is a saturated red
- **AND** (340, 250, 250), with shares of 0.6723 and 0.7980, is not

#### Scenario: Display P3 primaries, both sides of a BT.709 share of 0.8

- **WHEN** the 8-bit sRGB-coded colour (140, 60, 60) in Display P3 primaries is measured, whose
  red share is 0.7437 in its own primaries and 0.8016 in BT.709 primaries
- **THEN** it is a saturated red
- **AND** (139, 60, 60), with shares of 0.7407 and 0.7985, is not

#### Scenario: 625-line primaries, both sides of a BT.709 share of 0.8

- **WHEN** the 8-bit narrow-range colour (169, 90, 70) in 625-line BT.601 primaries is measured
  under the BT.1886 model, whose red share is 0.7955 in its own primaries and 0.8006 in BT.709
  primaries
- **THEN** it is a saturated red
- **AND** (168, 90, 70), with shares of 0.7929 and 0.7980, is not

#### Scenario: 525-line primaries, both sides of an own share of 0.8

- **WHEN** the 8-bit narrow-range colour (171, 90, 70) in 525-line BT.601 primaries is measured
  under the BT.1886 model, whose red share in its own primaries is just above 0.8
- **THEN** it is a saturated red
- **AND** (170, 90, 70), whose share is just below 0.8, is not

## MODIFIED Requirements

### Requirement: Saturated-red flag

The analysis core SHALL flag a pixel as a saturated red when its red share R/(R+G+B) is at least
0.8 (ISO 9241-391, 2014 draft, Annex C; WCAG 2.2, definition of general flash and red flash
thresholds) on linear light, in the content's own primaries or in BT.709 primaries. A pixel
without light is not a saturated red. The definition is an interpretation under
ITU-R BT.1702-3, Ofcom and NHK/JBA (ADR 0016, ADR 0048), as is the choice of primaries under
every rule set (ADR 0334).

#### Scenario: Just above the limit

- **WHEN** the 8-bit sRGB colour (205, 78, 78) in BT.709 primaries is measured, whose red share
  is 0.8003
- **THEN** it is a saturated red

#### Scenario: Just below the limit

- **WHEN** the 8-bit sRGB colour (204, 78, 78) in BT.709 primaries is measured, whose red share
  is 0.7985
- **THEN** it is not a saturated red

#### Scenario: Exactly at the limit

- **WHEN** the 10-bit narrow-range colour (992, 115, 584) in BT.709 primaries is measured under the
  BT.1886 model,
  whose light is 15,052,728, 14,245 and 3,748,937 units, a red share of exactly 0.8
- **THEN** it is a saturated red

#### Scenario: One unit of light below the limit

- **WHEN** the 10-bit narrow-range colour (891, 199, 518) in BT.709 primaries is measured under the
  BT.1886 model,
  whose light is 11,415,983, 147,333 and 2,706,663 units, a red share of 0.79999999
- **THEN** it is not a saturated red

#### Scenario: Black

- **WHEN** the 8-bit sRGB colour (0, 0, 0) is measured
- **THEN** it is not a saturated red
