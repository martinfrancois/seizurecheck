## ADDED Requirements

### Requirement: Equal-depth YCgCo uses its integer inverse

The core MUST convert equal-depth YCgCo samples by the integer inverse of ITU-T H.273 V4,
July 2024, section 8.3, equations 54 to 57. It MUST preserve bit depth and range and clip each
RGB result to the representable code limits. The same code arithmetic applies in both ranges;
the YCbCr narrow-range chroma scale MUST NOT be applied. Primaries and transfer independently
control photometry. ADR 0275 records the supported subset and missing-primary rule.

#### Scenario: Independent signed chroma

- **WHEN** the 8-bit sample Y 100, Cg 90, Co 200 is converted in either range
- **THEN** RGB is 210, 62, 66

#### Scenario: Exact upper code limit

- **WHEN** the 8-bit sample Y 128, Cg 128, Co 255 is converted
- **THEN** RGB is 255, 128, 1

#### Scenario: Beyond the upper code limit

- **WHEN** the 8-bit sample Y 129, Cg 128, Co 255 is converted
- **THEN** RGB is 255, 129, 2

#### Scenario: Neutral nominal narrow endpoints

- **WHEN** 8-bit neutral samples with Y 16 or 235 and Cg and Co 128 are converted
- **THEN** all RGB components equal Y
