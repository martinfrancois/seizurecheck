## MODIFIED Requirements

### Requirement: Stated colour tags

The decoder SHALL take each colour property a file states as stated and mark it as stated. It
SHALL refuse a file that states a value the analysis core has no counterpart for, with an error
that names the property and the value.

#### Scenario: A file that states all four properties

- **WHEN** a file tagged BT.2020 primaries, PQ transfer, BT.2020 non-constant matrix and narrow
  range is opened
- **THEN** the colour description holds those four values and all four are marked as stated

#### Scenario: Primaries without a counterpart

- **WHEN** a file tagged with the DCI-P3 primaries is opened
- **THEN** opening fails with an error that names the primaries and the tag `smpte431`

#### Scenario: A tag number without a name

- **WHEN** an MPEG-2 stream whose primaries tag is the number 200 is opened
- **THEN** opening fails with an error that names the primaries and the number 200

#### Scenario: Display P3 primaries with independently stated transfer and matrix

- **WHEN** the original FFV1 fixture tagged `smpte432`, BT.709 transfer, BT.709 matrix and narrow range is decoded
- **THEN** its one frame has `P3D65`, SDR video transfer, BT.709 matrix and narrow range, all marked as stated
- **AND** every sample equals the generated source
- **AND** BT.1886 photometry at 200 cd/m2 gives luminance 9407549 and 502775 units of 1/65536 cd/m2 at pixels 0 and 8 of the first row

#### Scenario: Unsupported matrices remain refused

- **WHEN** a Y'CbCr frame states the ICtCp matrix
- **THEN** the decoder refuses it by the name `ictcp`

#### Scenario: FCC with independent colour tags

- **WHEN** generated Y'CbCr files state FCC with BT.470BG primaries and SDR transfer in narrow range, or P3-D65 primaries and sRGB transfer in full range
- **THEN** each property is retained and marked as stated
- **AND** the decoder preserves every source sample
- **AND** conversion uses FCC weights 0.30, 0.59 and 0.11, not BT.601 weights

#### Scenario: Equal-depth YCgCo with stated primaries

- **WHEN** a planar file states matrix code 8, equal component bit depths and supported primaries
- **THEN** the decoder retains YCgCo, the primary set, transfer and range independently
- **AND** every decoded source sample is preserved
- **AND** conversion follows the equal-depth inverse in H.273 V4 section 8.3, equations 54 to 57

### Requirement: Missing colour tags

Except for absent primaries with a stated FCC or YCgCo matrix, for an unstated colour property, the decoder SHALL fill in a value and mark the
property as not stated: Y'CbCr is SDR video in narrow range, with the BT.709 matrix above 576
lines and the BT.601 matrix otherwise, and R'G'B' is sRGB in full range. This is an
interpretation, settled in `docs/adr/0042-photometric-model-per-standard-and-content-type.md` and
`docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md`.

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
