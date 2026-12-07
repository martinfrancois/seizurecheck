## MODIFIED Requirements

### Requirement: A turned square lattice of separated dots forms rows

The analysis core SHALL count discernible rows in the full-frame two-tone square dot lattices
specified below under the applicable pattern rule. Ofcom Annex 1 (2017), paragraphs 5 and 5.1,
and ITU-R BT.1702-3, Annex 1, Guideline 2, include rows of repeated elements. ADR 0237 records
the detector's interpretation and limits. ADR 0245 supplies its dot-row coherence decision.
ADR 0093 supplies the NHK/JBA limits and the separate
stationary pair count for ISO 9241-391:2016.

#### Scenario: Stationary rows between the scan directions

- **WHEN** round white dots 10 pixels wide repeat every 20 pixels on black in a 1920 by 1080
  frame turned by 12 degrees for 16 frames at 30 frames per second
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each report a stationary pattern failure

#### Scenario: Fine rows between the scan directions

- **WHEN** dots of diameter 3.5 pixels repeat every 7 pixels along direction (1002, 213)
  across a 640 by 360 frame for one second
- **THEN** all four pattern rule sets MUST report a stationary pattern failure

#### Scenario: Different pitches and phases

- **WHEN** stationary rows fill a 640 by 360 frame at angles of -17, 22.5 and 32 degrees,
  with respective pitches of 16, 24 and 28 pixels, dot diameters of half a pitch and offsets
  along the row of 3, 9 and 15 pixels
- **THEN** each of the four rule sets fails, including for dark dots on a light background

#### Scenario: A smaller stationary pattern

- **WHEN** the 12-degree arrangement covers a 320 by 216 rectangle in a 640 by 360 frame
- **THEN** each rule set passes

#### Scenario: A sparse grating

- **WHEN** stationary slanted stripes repeat every 20 units of the coordinate twice the column
  plus the row, with 5 light units per period, across a 640 by 360 frame
- **THEN** all four rule sets report a pattern failure

#### Scenario: Fine dots at two subpixel phases

- **WHEN** a 640 by 360 black frame holds white round dots for one second with basis
  (943, -400), pitch 3072 and diameter 1536 in units of 1/1024 pixel
- **AND** the two lattice coordinates have offsets (371, 5811) or (6598, 2013)
- **THEN** all four pattern rule sets MUST report a stationary pattern failure

#### Scenario: Fine dots below the stationary area limit

- **WHEN** that fine-dot arrangement occupies a 320 by 216 rectangle in a 640 by 360
  frame for one second
- **THEN** all four pattern rule sets MUST pass

#### Scenario: Excluded textures retain their verdicts

- **WHEN** the existing checkerboard and binary-noise controls are analysed
- **THEN** their verdicts and uncounted-pattern warnings MUST retain their expected values

### Requirement: Fine gratings retain coherence between scan directions

The analysis core SHALL report the full-frame fine gratings below as stationary pattern
failures under all four pattern rule sets. Ofcom Annex 1 (2017), paragraphs 5 and 5.1,
and ITU-R BT.1702-3, Annex 1, Guideline 2, include discernible regular patterns in any
orientation. ADR 0093 supplies the NHK/JBA and ISO readings.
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
