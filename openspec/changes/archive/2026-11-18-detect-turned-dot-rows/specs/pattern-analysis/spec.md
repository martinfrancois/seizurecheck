## ADDED Requirements

### Requirement: A turned square lattice of separated dots forms rows

The analysis core SHALL count discernible rows in the full-frame two-tone square dot lattices
specified below under the applicable pattern rule. Ofcom Annex 1 (2017), paragraphs 5 and 5.1,
and ITU-R BT.1702-3, Annex 1, Guideline 2, include rows of repeated elements. ADR 0237 records
the detector's interpretation and limits. ADR 0093 supplies the NHK/JBA limits and the separate
stationary pair count for provisional ISO 9241-391.

#### Scenario: Stationary rows between the scan directions

- **WHEN** round white dots 10 pixels wide repeat every 20 pixels on black in a 1920 by 1080
  frame turned by 12 degrees for 16 frames at 30 frames per second
- **THEN** ITU-R, Ofcom, provisional ISO and NHK/JBA each report a stationary pattern failure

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
