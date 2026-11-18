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

- **WHEN** a Y'CbCr frame states the FCC matrix
- **THEN** the decoder refuses it by the name `fcc` instead of substituting BT.601
