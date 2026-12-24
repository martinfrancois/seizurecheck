# Decoding

## ADDED Requirements

### Requirement: An animated WebP or AVIF with an ICC profile

When an animated WebP or the sample entry of an AVIF image sequence embeds one of the two profiles
identified in ADR 0424, the decoder SHALL use its primaries and transfer function. Matrix and range SHALL
stay those of the pictures. For any other profile it SHALL give no verdict and name the profile. It SHALL
give none where the file does not tell which colours all its pictures have. See ADR 0611.

#### Scenario: A Display P3 profile

- **WHEN** an animated WebP, or an AVIF with a `colr` box of type `prof` or `rICC`, embeds the Compact
  Display P3 v4 profile and its pictures state no primaries and no transfer function
- **THEN** the report names `smpte432` primaries and `iec61966-2-1` transfer
- **AND** no rule set says that the file does not state them

#### Scenario: An unsupported profile

- **WHEN** an animated WebP or an AVIF embeds the linear Compact scRGB v2 profile
- **THEN** there is no verdict and the reason names the profile

#### Scenario: Two profiles

- **WHEN** the sample entry of an AVIF embeds two profiles, or its sample entries do not all have the same one
- **THEN** there is no verdict and the reason says so

#### Scenario: A profile that not every viewer finds

- **WHEN** the header of a WebP does not announce the profile it holds, or the profile stands after the
  pictures
- **THEN** there is no verdict and the reason says so

#### Scenario: Other colours beside a profile

- **WHEN** the pictures or the `nclx` box of an AVIF state other primaries or another transfer function than
  its profile
- **THEN** there is no verdict, and the reason names the profile and the other colours
