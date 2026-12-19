## MODIFIED Requirements

### Requirement: Vivid red inside the flash area refuses the relaxed tier

Under NHK/JBA rule 1 (3), revision of 1 April 2020, when the luminance flash area exceeds a
quarter of the frame, the rule set SHALL fail at the three-flash limit if any pixel in it has a
red transition in the same second. A sampled or gradual transition under either red test
suffices. This interpretation of rule 1 (1) and (3) in ADR 0407 preserves the duration of the
tier use. A red transition outside the area SHALL NOT refuse or reset the tier.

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

#### Scenario: A single gradual red transition inside the flash area

- **WHEN** the luminance flash area exceeds a quarter of the frame and a pixel in it has a
  gradual red transition in that second without a sampled red transition
- **THEN** the rule set reports a luminance flash limit failure under rule 1 (3)
- **AND** that single red transition does not cause a rule 1 (1) failure

#### Scenario: A red transition expires during a batch

- **WHEN** a red transition on a flashing pixel is still in the one-second window when the
  luminance flash area first exceeds a quarter of the frame, but leaves the window before
  the end of the batch
- **THEN** the first such frame has the same rule 1 (3) failure as when analysed frame by frame
- **AND** the expired transition does not refuse the tier on later frames

### Requirement: Red flashes have no relaxed tier

The rule set SHALL fail at a frame when the pixels with more than three red flashes, counted as
more than six red transitions, within one second are more than 25% of the pixels of the frame,
whatever the strength and the duration of the flashing. This is an interpretation, recorded in
ADR 0016, and a result lists it as `red-has-no-relaxed-tier`.

#### Scenario: Red flashes that the tier would allow as luminance flashes

- **WHEN** half of the frame changes seven times within one second between grey 60 and the red
  primary, which are 33.48 cd/m2 apart
- **THEN** the rule set reports a red flash failure under rule 1 (1) and a luminance flash
  failure at the three-flash limit under rule 1 (3) for the same pixels (ADR 0407)
- **AND** the result has no relaxed-tier warning

#### Scenario: Exactly a quarter of the frame

- **WHEN** 16 of 64 pixels have seven red transitions within one second
- **THEN** the rule set passes
- **AND** with 17 pixels it fails
