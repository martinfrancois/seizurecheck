## MODIFIED Requirements

### Requirement: A red transition needs a chromaticity distance of more than 0.2

Under ISO 9241-391, 5.2.3 of the 2014 draft, a change SHALL be a red transition when exactly one
of the two colours is a saturated red and they are more than 0.2 apart on the CIE 1976 u'v'
diagram. The number is the standard's own, so a result lists no interpretation for it. A distance
of exactly 0.2 would not be far enough. The distance is compared on the exact fractions u' and v'
are, as ADR 0210 records.

#### Scenario: The nearest distance above 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (197, 96, 37), a saturated red, and
  (194, 66, 217), which are 0.20000023 apart and differ by 0.01 cd/m2
- **THEN** each change is a red transition

#### Scenario: The nearest distance below 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (210, 96, 56), a saturated red, and
  (197, 73, 230), which are 0.19999620 apart
- **THEN** no change is a red transition

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** a frame of 8-bit BT.709 video in narrow range flashes on the display of Ofcom's
  voltage table between (129, 16, 16), a saturated red, and (111, 63, 92), which are 0.2000189
  apart and would be 0.1999999 apart with u' and v' rounded to 1/65,536
- **THEN** each change is a red transition
