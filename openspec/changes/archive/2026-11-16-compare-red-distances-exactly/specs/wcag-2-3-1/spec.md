## MODIFIED Requirements

### Requirement: A red transition needs a chromaticity distance of more than 0.2

Under WCAG 2.2, note 3 of the definition of general flash and red flash thresholds, a change
SHALL count as a red transition when exactly one of the two colours is a saturated red, with a
red share of 0.8 or more, and the two are more than 0.2 apart on the CIE 1976 u'v' diagram. The
rule set uses this definition for WCAG 2.0 and 2.1 too, as ADR 0010 records. The distance is
compared on the exact fractions u' and v' are, as ADR 0210 records.

#### Scenario: The nearest distance above 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (197, 96, 37), a saturated red, and
  (194, 66, 217), which are 0.20000023 apart and differ by 0.01 cd/m2
- **THEN** each change is a red transition

#### Scenario: The nearest distance below 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (210, 96, 56), a saturated red, and
  (197, 73, 230), which are 0.19999620 apart
- **THEN** no change is a red transition

#### Scenario: A distance of exactly the limit

- **WHEN** the distance of the rule set is set to 1/4 and two colours are exactly 16,384 units of
  1/65,536 apart
- **THEN** they are not far enough apart, because the text asks for more than the limit

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** a frame of 8-bit BT.709 video in narrow range flashes on a BT.1886 display between
  (210, 25, 29), a saturated red, and (173, 105, 144), which are 0.2000166 apart and would be
  0.1999990 apart with u' and v' rounded to 1/65,536
- **THEN** each change is a red transition
