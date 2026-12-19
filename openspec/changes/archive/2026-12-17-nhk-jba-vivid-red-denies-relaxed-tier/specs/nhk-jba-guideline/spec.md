## ADDED Requirements

### Requirement: Vivid red inside the flash area refuses the relaxed tier

When the luminance flash area exceeds the area limit and at least one pixel in that flash area
also has a vivid red transition within the current one-second window, the relaxed tier SHALL be
refused on that frame and the rule set SHALL fail at the three-flash limit under rule 1 (3), with
no relaxed-tier warning for that use. Vivid red outside the luminance flash area SHALL NOT refuse
or reset the tier.

#### Scenario: Vivid red on a pixel inside the luminance flash area

- **WHEN** more than 25% of the frame has seven gentle luminance transitions within one second and
  at least one of those flashing pixels also has a vivid red transition within the same one-second
  window
- **THEN** the rule set fails with a luminance flash limit failure naming rule 1 (3)
- **AND** no relaxed-tier warning is issued for that use

#### Scenario: A vivid red pixel outside the luminance flash area

- **WHEN** half of the frame has gentle luminance transitions lasting longer than two seconds and
  a single pixel outside that half has an equal-luminance vivid red transition during the span
- **THEN** the rule set still fails for the duration of the relaxed tier without resetting the
  ongoing use
