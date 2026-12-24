# Decoding

## ADDED Requirements

### Requirement: ICC profiles that are recognised

The decoder SHALL recognise an ICC profile as sRGB or Display P3 when its nine numbers for red, green and blue are
each within 32 / 65,536 of that colour space, and each of its three curves is the sRGB curve to within half of a
step between two values of 8 bits. It SHALL NOT recognise a profile with a tag that a viewer can follow in place of
those, unless it is a `cicp` tag with the same colours, or one that does not lead from RGB to XYZ. See ADR 0618.

#### Scenario: The same colours in other bytes

- **WHEN** a file embeds the Compact sRGB v2 "magic" profile, which holds the sRGB curve in a table of 182 values
- **THEN** the report names `bt709` primaries and `iec61966-2-1` transfer, as for the Compact sRGB v4 profile

#### Scenario: Primaries at the edge

- **WHEN** one number of an sRGB profile is off by 32 / 65,536, and in another file by 33 / 65,536
- **THEN** the first profile is recognised and the second is not

#### Scenario: A curve at the edge

- **WHEN** a table of 1,024 values holds 14,176 at the value 512, where the sRGB curve has 14,056.9 and half of a step
  is 119.7, and in another file 14,177
- **THEN** the first profile is recognised and the second is not

#### Scenario: One other curve

- **WHEN** the curve of one channel alone is a power of 2.2
- **THEN** the profile is not recognised

#### Scenario: Tables of colours

- **WHEN** an sRGB profile also holds the tag `A2B0`
- **THEN** the profile is not recognised

#### Scenario: A code of the colours

- **WHEN** an sRGB profile also holds a `cicp` tag with the codes 1, 13, 0 and 1, and in another file 1, 16, 0 and 1
- **THEN** the first profile is recognised and the second is not

#### Scenario: A tag twice

- **WHEN** the table of an sRGB profile names the curve of red twice
- **THEN** the profile is not recognised

## MODIFIED Requirements

### Requirement: A PNG with an embedded ICC profile

When an `iCCP` chunk supplies the colour description of a still or animated PNG, the
decoder SHALL recognise each profile that means sRGB or Display P3 (see "ICC profiles
that are recognised"). It SHALL use full-range RGB and the sRGB curve with BT.709 or
P3-D65 primaries respectively. For any other such profile it SHALL give no verdict and
name the profile. A usable `cICP` chunk takes precedence.
The report MUST NOT say the profile left the colours unstated.

#### Scenario: A Display P3 picture

- **WHEN** the embedded profile is Compact Display P3 v4
- **THEN** the report names `smpte432` primaries and `iec61966-2-1` transfer
- **AND** no rule set lists `colour-without-a-tag`

#### Scenario: A different profile with a familiar name

- **WHEN** the `iCCP` chunk named sRGB holds the linear Compact scRGB v2 profile
- **THEN** there is no verdict and the reason names the unsupported ICC profile

#### Scenario: A higher priority description

- **WHEN** the same picture has a `cICP` chunk stating BT.709 primaries, sRGB transfer and full range
- **THEN** the report gives the colours from `cICP`

### Requirement: An animated WebP or AVIF with an ICC profile

When an animated WebP or the sample entry of an AVIF image sequence embeds a recognised profile, the
decoder SHALL use its primaries and transfer function. Matrix and range SHALL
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

### Requirement: An MP4 or MOV video with an ICC profile

When the sample entry of an MP4 or MOV video embeds a recognised profile, the decoder SHALL use its primaries and
transfer function. Matrix and range SHALL stay those of the pictures. For any other profile it SHALL give no verdict
and name the profile. It SHALL give none where the file does not tell which colours all its pictures have. See ADR
0617.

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
