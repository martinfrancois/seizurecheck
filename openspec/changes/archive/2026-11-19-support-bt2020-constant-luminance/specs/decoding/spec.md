## ADDED Requirements

### Requirement: BT.2020 constant-luminance transfer selection

For H.273 V4 section 8.3 matrix code 10, the decoder MUST accept explicit transfer
codes 1, 6, 14 and 15 using their shared reconstruction curve. It MUST check the
exact tag before grouping it as SDR video. Other or absent transfer tags MUST
produce no verdict. Supported primaries, range, component depth and layout MUST
retain their independent meanings; decoded sample values MUST remain unchanged.

#### Scenario: Shared transfer curve aliases

- **WHEN** a supported planar file states matrix 10 and transfer 1, 6, 14 or 15
- **THEN** its colour description selects BT.2020 constant-luminance reconstruction
- **AND** its samples, stated primaries and range are retained

#### Scenario: A different SDR curve

- **WHEN** matrix 10 is paired with transfer 4, 5 or 7
- **THEN** decoding refuses the unsupported combination before analysis
- **AND** the transfer is not silently treated as the BT.709 reconstruction curve

#### Scenario: Missing reconstruction curve

- **WHEN** matrix 10 has no transfer tag
- **THEN** decoding refuses the missing reconstruction curve

#### Scenario: Missing primaries

- **WHEN** matrix 10 states a supported reconstruction curve but no primaries
- **THEN** the existing BT.2020 primary fallback applies and is marked as unstated

## MODIFIED Requirements

### Requirement: Missing colour tags

Except for absent primaries with FCC or YCgCo, and absent transfer with matrix 10,
the decoder SHALL fill missing properties and mark them unstated. Y'CbCr defaults
to SDR video, narrow range, BT.709 matrix above 576 lines and BT.601 otherwise.
R'G'B' defaults to sRGB and full range. ADRs 0042, 0075 and 0279 record these
interpretations.

#### Scenario: Untagged Y'CbCr of 576 lines

- **WHEN** a Y'CbCr file of 576 lines without colour tags is opened
- **THEN** the colour description is the BT.601 matrix, the 625-line primaries, SDR video and
  narrow range, and none of the four is marked as stated

#### Scenario: Untagged Y'CbCr of 577 lines

- **WHEN** a Y'CbCr file of 577 lines without colour tags is opened
- **THEN** the colour description is the BT.709 matrix and primaries, SDR video and narrow range

#### Scenario: Untagged R'G'B'

- **WHEN** an R'G'B' file without colour tags is opened
- **THEN** the colour description is sRGB primaries and transfer in full range, and the matrix is
  marked as stated

For FCC, the decoder MUST refuse absent primaries rather than infer an unsupported historical
primary set or substitute BT.601. ADR 0260 narrows the interpretation of ADR 0075 for this case.

#### Scenario: FCC without primaries

- **WHEN** a generated FCC file states no primaries
- **THEN** opening fails with an error naming the absent primaries
- **AND** no frame is yielded

YCgCo MUST have supported stated primaries; its matrix alone supplies no primary set.
ADR 0275 narrows the missing-primary interpretation of ADR 0075 for this case.

#### Scenario: YCgCo without primaries

- **WHEN** a YCgCo file states no primaries
- **THEN** opening fails with an error naming the absent primaries and yields no frame
