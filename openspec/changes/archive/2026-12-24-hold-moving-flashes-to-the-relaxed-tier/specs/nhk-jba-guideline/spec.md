## ADDED Requirements

### Requirement: A flash that moves has the limits of rule 1 (3)

Rule 1 of the revision of 1 April 2020 names no exception for an object that moves. So a flash that moves with more than
three flashes within one second SHALL pass only when it has at most five, changes by 40 cd/m2 or less, lasts no more
than 2 seconds in a row and holds no red transition within the second. On PQ and HLG content the change SHALL have the
strength limit of the reading for HDR content. This is an interpretation, recorded in ADR 0600.

#### Scenario: A strong flash that moves

- **WHEN** a patch over 30% of the frame moves and changes seven to ten times within a second between black and white
- **THEN** the rule set fails under rule 1 (3) from the seventh change on, for more than six changes
- **AND** with six changes it passes without a warning

#### Scenario: A gentle flash that moves

- **WHEN** the patch changes seven to ten times within a second between two greys 24.11 cd/m2 apart
- **THEN** the rule set passes with the warning of the relaxed tier
- **AND** with eleven changes it fails for more than ten changes

#### Scenario: The strength on both sides of the limit

- **WHEN** seven changes of the patch are of exactly 40 cd/m2
- **THEN** the rule set passes with the warning, and at 1/65,536 cd/m2 more it fails

#### Scenario: The strength on HDR content

- **WHEN** seven changes of the patch start from a darker state of 1,004.19 cd/m2 in PQ content
- **THEN** the rule set passes with the warning for a brighter state of 1,251.04 cd/m2, and fails for one of
  1,264.19 cd/m2, more than a quarter above the darker one

#### Scenario: The duration on both sides of the limit

- **WHEN** the gentle patch changes at every third frame at 30 frames per second, from frame 3 to frame 63
- **THEN** the rule set passes with the warning, and with a first change at frame 2 it fails at frame 63

#### Scenario: Vivid red in the patch

- **WHEN** one of the 1,000 columns, within the gentle patch, changes to and from a saturated red
- **THEN** the rule set fails for more than six changes
- **AND** when the only red transitions are outside the patch or older than one second, it passes with the warning

#### Scenario: A light that comes on elsewhere

- **WHEN** another 29% of the frame turns white and stays white at the third change of the gentle patch
- **THEN** the rule set passes with the warning
