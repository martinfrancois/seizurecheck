## MODIFIED Requirements

### Requirement: The limit a failure broke

Each failure SHALL name the limit it broke: the flash limit, the flashes, strength or duration of
a relaxed tier, the limit on scene changes, the limit of flashes that move across the picture, or the area
limit of a pattern rule. A failure of a
tier's strength SHALL give the strength limit, and one of its duration the times of the two
transitions the duration runs between.

#### Scenario: The duration of the relaxed tier

- **WHEN** flashing under the relaxed tier of the NHK/JBA guideline runs from a transition at
  0.5 s to one at 2.75 s
- **THEN** the failure names the tier's duration limit with those two times and a measured 2.25 s
  against a limit of more than 2 s

#### Scenario: A flash that moves

- **WHEN** a failure was found by the count over the whole frame alone
- **THEN** the JSON report names its limit `moving_flashes`, with the transitions in one second and the area

#### Scenario: A red flash that moves

- **WHEN** the count over the whole frame found a red flash
- **THEN** the JSON report gives a failure of kind `red_flash` with the limit `moving_flashes`
