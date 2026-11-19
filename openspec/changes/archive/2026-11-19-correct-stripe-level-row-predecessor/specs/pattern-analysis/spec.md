## ADDED Requirements

### Requirement: Cached stripe levels use the matched preceding scan sample

A cached stripe level MUST come from the matched preceding sample on the same scan line.
At a row boundary, reuse MUST read the preceding row rather than an older row. A skipped
predecessor or a new band MUST trigger fresh level calculation when reuse is unavailable.
ADR 0272 records this implementation correction; stripe-level and pulse thresholds are unchanged.

#### Scenario: First-column dark stripe after a bright stripe

- **WHEN** scanner-generated horizontal four-sample stripes alternate 200 and 0 cd/m² in a 64×128 plane, and the admitted column-zero dark stripe starts at row 4
- **THEN** its levels at rows4 and5 MUST both be 0, including when the cached level two rows earlier is 200

#### Scenario: Skipped predecessor and independent band start

- **WHEN** a vertical or diagonal stripe reaches a new row and its preceding sample was skipped or lies outside the current band's cached rows
- **THEN** the pixel MUST compute the level from its stripe's samples rather than reuse an older row's entry

#### Scenario: Direction and stripe matching remain required

- **WHEN** a cached predecessor does not match the pixel's stripe under the existing geometry rules
- **THEN** the pixel MUST retain the existing fresh-calculation or no-level behavior
