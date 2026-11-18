## ADDED Requirements

### Requirement: Fine gratings retain coherence between scan directions

The analysis core SHALL report the full-frame fine gratings below as stationary pattern
failures under all four pattern rule sets. Ofcom Annex 1 (2017), paragraphs 5 and 5.1,
and ITU-R BT.1702-3, Annex 1, Guideline 2, include discernible regular patterns in any
orientation. ADR 0093 supplies the NHK/JBA and provisional ISO readings.
ADR 0247 records the coherence measurement.

#### Scenario: Fine grating at both reported phases

- **WHEN** a 640 by 360 frame holds a black/white grating for one second whose white
  pixels satisfy abs((400*x + 943*y + phase) modulo 3072 - 1536) <= 768
- **AND** phase is 5811 or 2013
- **THEN** all four pattern rule sets MUST report a stationary pattern failure

#### Scenario: A fine grating below the stationary area limit

- **WHEN** the same grating occupies a 320 by 216 rectangle in a 640 by 360 frame
- **THEN** all four pattern rule sets MUST pass

#### Scenario: Excluded textures

- **WHEN** the existing checkerboard and binary-noise controls are analysed
- **THEN** their verdicts and uncounted-pattern warnings MUST retain their expected values
