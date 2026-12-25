# decoding Specification Delta

## MODIFIED Requirements

### Requirement: An MP4 or MOV video with an ICC profile

When the sample entry of an MP4 or MOV video, or one that is the header of a stream, embeds a recognised profile, the
decoder SHALL use its primaries and transfer function. Matrix and range SHALL stay those of the pictures. For any
other profile it SHALL give no verdict and name the profile. It SHALL give none where the file does not tell which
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

#### Scenario: A copy in Matroska

- **WHEN** the header of a Matroska, MOV or MP4 stream is the whole sample entry of a MOV track without colour tags,
  which has a `colr` box with a profile
- **THEN** the profile counts as in a MOV file: the video is measured with its colours or gets no verdict

#### Scenario: Other colour tags in the header of a copy

- **WHEN** such an entry has a recognised profile and a `colr` box with the tags of BT.709
- **THEN** there is no verdict, and the reason names the profile and the other colours

#### Scenario: Two profiles

- **WHEN** the sample entry of a video embeds two profiles, or one and the entry in the header of its stream another
- **THEN** there is no verdict and the reason says so

#### Scenario: A damaged box with the colours

- **WHEN** a `colr` box in the sample entry of a video states a size that does not fit in the entry
- **THEN** there is no verdict, and the reason names the box and its size
