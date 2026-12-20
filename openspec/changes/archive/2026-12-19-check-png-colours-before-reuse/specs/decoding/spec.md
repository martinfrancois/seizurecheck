## ADDED Requirements

### Requirement: Check the colour description before measuring a PNG

The decoder SHALL check the length, matrix and range of a `cICP` chunk even
without an embedded profile. An `sRGB` chunk SHALL contain one rendering intent
byte from 0 to 3. The decoder SHALL refuse repeated chunks of either type and
identify the error before using the description.

#### Scenario: Different primaries in two chunks

- **WHEN** an animation states BT.709 then Display P3 in two `cICP` chunks and has no profile
- **THEN** the decoder refuses the repeated chunk

#### Scenario: A malformed rendering intent

- **WHEN** a PNG states a gamma and its `sRGB` chunk is empty or gives rendering intent 4
- **THEN** the decoder refuses the `sRGB` chunk and names the length or intent

### Requirement: Colour chunks after the default image

When an animated PNG has a separate default image, the decoder SHALL refuse
an `iCCP`, `cICP` or `sRGB` chunk between that image and the first animation
frame. The reason SHALL name the chunk and its location.

#### Scenario: A second profile after the default image

- **WHEN** the header states sRGB in an ICC profile and a Display P3 profile follows the default image
- **THEN** the decoder identifies the late `iCCP` chunk and gives no verdict
