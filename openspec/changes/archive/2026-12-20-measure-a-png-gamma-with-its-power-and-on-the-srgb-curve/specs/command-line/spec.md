## ADDED Requirements

### Requirement: A PNG that states a gamma is measured with its power and as other viewers show it

The command SHALL measure the frames of a PNG that states a gamma again on the sRGB curve and,
where FFmpeg's tag names a display gamma for the value, with that gamma and on a television, each
under the rule sets whose model of it is new. A rule set SHALL fail when any measurement fails,
and each failure SHALL name its display. This is recorded in ADR 0441.

#### Scenario: The gamma FFmpeg 4 and 5 wrote

- **GIVEN** an animated PNG with a `gAMA` chunk of 50,994 and a `cHRM` chunk that flashes between
  black and the grey 80 five times a second for three seconds
- **WHEN** the command checks it
- **THEN** ITU-R BT.1702-3, WCAG 2.3.1, the Trace proposal and NHK/JBA fail, and each failure
  names the PNG gamma model of 50,994

#### Scenario: A gamma of 1 / 1.8

- **GIVEN** the same file with a `gAMA` chunk of 55,556, with or without the `cHRM` chunk
- **WHEN** the command checks it
- **THEN** the same four rule sets fail, and the summary says the file was measured with the
  power it states and on the sRGB curve

#### Scenario: A gamma beside 1 / 2.2

- **GIVEN** an animated PNG with a `gAMA` chunk of 45,554 that flashes between the greys 12 and 90
- **WHEN** the command checks it
- **THEN** the same four rule sets fail at the stated power, and each lists the 2.2 power, the
  BT.1886 display and the sRGB curve in `also_measured_with`

#### Scenario: A flash only the sRGB curve shows

- **GIVEN** an animated PNG with a `gAMA` chunk of 33,333 that flashes between black and the grey
  90
- **WHEN** the command checks it
- **THEN** the same four rule sets fail on the sRGB curve, and pass under the lenient reading of
  `stated-png-gamma-also-as-other-viewers-show-it`
