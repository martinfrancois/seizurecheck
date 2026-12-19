## RENAMED Requirements

- FROM: `### Requirement: The second red test adds red findings alone`
- TO: `### Requirement: The second red test also determines eligibility for the NHK/JBA relaxed tier`

## MODIFIED Requirements

### Requirement: A relaxed tier decides in place of the flash limit

Where a rule set has a relaxed tier, exceeding the luminance flash area limit alone SHALL NOT
cause a failure. For an area over the limit, each broken limit of the tier SHALL have its own
unbroken spans of failing frames. When a red transition refuses the NHK/JBA relaxed tier, the
rule set SHALL report the flash limit for luminance under rule 1 (3). Red flashes SHALL
keep their own flash limit. See ADR 0050, ADR 0086 and ADR 0407.

#### Scenario: Two limits of the tier broken at once

- **WHEN** flashing breaks the strength limit from frame 8 and the limit on flashes from frame 12
- **THEN** the result has one failure for each limit, in the order they began

#### Scenario: A red flash under a rule set with a tier

- **WHEN** more than a quarter of the frame has seven red transitions within one second under
  the NHK/JBA guideline
- **THEN** the rule set fails for the flash limit of its red rule

### Requirement: A pass through a relaxed tier draws a warning

A result SHALL list warnings in start order. A warning never changes the verdict. Each unbroken
span above the luminance area limit SHALL draw one warning if the relaxed tier applies and all
its limits hold throughout, and none if any frame breaks a limit or a red transition refuses
the tier. A rule set with a tier SHALL list `relaxed-tier-above-three-flashes` exactly when
that area limit was exceeded. See ADR 0087 and ADR 0407.

#### Scenario: Flashing that breaks the tier

- **WHEN** the same pixels change between black and white
- **THEN** the rule set fails for the strength and the result has no warning

#### Scenario: Three flashes

- **WHEN** a video never has more than three flashes within one second
- **THEN** the result has no warning and does not list `relaxed-tier-above-three-flashes`

### Requirement: The second red test also determines eligibility for the NHK/JBA relaxed tier

The second red test SHALL affect only red flashes and, under NHK/JBA rule 1 (3), refusal of the
relaxed tier and its effect on the warning. When the luminance flash area exceeds a quarter of
the frame, a red transition under either test on a pixel in that area in the same second rules
out the tier (ADR 0407). With two red tests the count timelines SHALL come in the order
luminance, red, scene changes. Other content SHALL keep the order of ADR 0325. See ADR 0334.

#### Scenario: Greys in any primaries

- **WHEN** a full frame of 8-bit sRGB-coded greys at 15 frames per second shows the codes 0, 69,
  97, 69, 118, 0, 0, 108, 108, 0, 0, 108, 108, 0, 0, 108, 108, 108, 0, 97, 85, 0 and 149, read in
  625-line BT.601, Display P3, cinema-white P3 or BT.2020 primaries
- **THEN** every rule set has the verdict, the failures, the warnings and the counts it has on
  the same greys in BT.709 primaries

#### Scenario: A red count of the BT.709 test under the NHK/JBA guideline

- **WHEN** the whole frame of 10-bit narrow-range PQ content in BT.2020 primaries cuts once from
  black to (544, 457, 311), a saturated red in BT.709 primaries only
- **THEN** the count timelines of the NHK/JBA guideline come luminance, red, scene changes

#### Scenario: The count order of a BT.709 video

- **WHEN** a full frame of 8-bit sRGB content at 25 frames per second shows the greys 0, 65, 90,
  91 and 92 from frames 0, 5, 10, 25 and 40 and (255, 0, 0) from frame 45, and ITU-R BT.1702-3
  reports the video from 1.8 s on
- **THEN** its count timelines come red, then luminance, the order the two readings of
  luminance transitions give them

#### Scenario: Only the BT.709 red test refuses the relaxed tier

- **WHEN** gentle luminance flashing would pass through the NHK/JBA relaxed tier and the only
  red transition inside the flash area is one that the BT.709 test alone counts
- **THEN** the rule set fails at the luminance flash limit under rule 1 (3)
- **AND** a control clip with the same gentle flashing and no red transition under either test
  passes with a relaxed-tier warning
