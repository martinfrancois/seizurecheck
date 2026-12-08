## MODIFIED Requirements

### Requirement: Saturated-red flag

The analysis core SHALL flag a pixel as a saturated red when its red share R/(R+G+B) is at least
0.8 (ISO 9241-391:2016, Annex E; WCAG 2.2, definition of general flash and red flash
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
