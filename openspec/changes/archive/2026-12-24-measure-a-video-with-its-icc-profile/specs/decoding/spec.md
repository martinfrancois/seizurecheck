# decoding Specification Delta

## ADDED Requirements

### Requirement: An MP4 or MOV video with an ICC profile

When the sample entry of an MP4 or MOV video embeds one of the two profiles identified in ADR 0424, the decoder
SHALL use its primaries and transfer function. Matrix and range SHALL stay those of the pictures. For any other
profile it SHALL give no verdict and name the profile. It SHALL give none where the file does not tell which
colours all its pictures have. See ADR 0617.

#### Scenario: A profile and no colour tags

- **WHEN** an MP4 or MOV video without colour tags has a `colr` box of type `prof` or `rICC` with the Compact
  Display P3 v4 profile
- **THEN** the report names `smpte432` primaries and `iec61966-2-1` transfer, and says that the file does not
  state the matrix

#### Scenario: An unsupported profile

- **WHEN** a video with or without colour tags embeds the linear Compact scRGB v2 profile
- **THEN** there is no verdict and the reason names the profile

#### Scenario: Other colours beside a profile

- **WHEN** a video that states BT.709 embeds a recognised profile
- **THEN** there is no verdict, and the reason names the profile and the other colours

#### Scenario: The gamma of PNG pictures beside a profile

- **WHEN** a MOV video of PNG pictures that state a gamma embeds a recognised profile
- **THEN** there is no verdict, and the reason names the profile and the gamma

#### Scenario: Two profiles

- **WHEN** the sample entry of a video embeds two profiles
- **THEN** there is no verdict and the reason says so

#### Scenario: A damaged box with the colours

- **WHEN** a `colr` box in the sample entry of a video states a size that does not fit in the entry
- **THEN** there is no verdict, and the reason names the box and its size
