## ADDED Requirements

### Requirement: The luma weights of FCC

FCC MUST use luma weights 0.30, 0.59 and 0.11, as defined by ITU-T H.273 V4, July 2024,
section 8.3, Table 4 and equations 30 to 38 and 45 to 47. Primaries and transfer continue to
control photometry independently, as ADR 0260 records.

#### Scenario: FCC chroma differs from BT.601

- **WHEN** the 8-bit narrow-range FCC pixel Y' 200, Cb 60, Cr 90 is converted
- **THEN** the result is R' 148, G' 249, B' 82

#### Scenario: FCC neutral endpoints

- **WHEN** neutral FCC black or white is converted in either range at 8, 10, 12 or 16 bits
- **THEN** every RGB component retains the input luma code value

## MODIFIED Requirements

### Requirement: Y'CbCr is converted to R'G'B' in integers

The analysis core SHALL convert a Y'CbCr pixel to R'G'B' code values of the same bit depth and
range, with the matrix and the range of the frame's colour description: FCC, BT.601, BT.709 or BT.2020
non-constant luminance, narrow or full range. It SHALL use integer arithmetic only, round to the
nearest code value and limit the result to the code values of the bit depth. The form of the
conversion is an interpretation, recorded in ADR 0058.

#### Scenario: Narrow-range white in BT.709

- **WHEN** the 8-bit narrow-range BT.709 pixel Y' 235, Cb 128, Cr 128 is converted
- **THEN** the result is R' 235, G' 235, B' 235

#### Scenario: Narrow-range red in BT.709

- **WHEN** the 8-bit narrow-range BT.709 pixel Y' 63, Cb 102, Cr 240 is converted
- **THEN** the result is R' 235, G' 17, B' 16

#### Scenario: The matrix changes the result

- **WHEN** the 8-bit narrow-range pixel Y' 81, Cb 90, Cr 240 is converted
- **THEN** the result is R' 235, G' 16, B' 15 with the BT.601 matrix
- **AND** the result is R' 253, G' 37, B' 12 with the BT.709 matrix

#### Scenario: A result outside the code values

- **WHEN** the 8-bit narrow-range BT.709 pixel Y' 255, Cb 255, Cr 255 is converted
- **THEN** the result is R' 255, G' 174, B' 255
