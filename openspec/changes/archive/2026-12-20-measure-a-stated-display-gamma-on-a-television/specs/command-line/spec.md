## ADDED Requirements

### Requirement: A file that states a display gamma is also measured on a television

The command SHALL measure the frames of a file that states a display gamma of 2.2 or 2.8 a second
time, given the transfer function of SDR video, under the rule sets whose photometric model of SDR
video differs from their model of the stated display. A rule set SHALL fail when either
measurement fails. The fields of an interlaced file SHALL be measured on one display: the stated
one for a gamma of 2.2, the television for a gamma of 2.8.
This is recorded in ADR 0433.

#### Scenario: Full-range Y'CbCr tagged code 4

- **GIVEN** a Matroska file of full-range Y'CbCr greys tagged transfer code 4 that flashes between
  the greys 232 and 255 five times a second for three seconds
- **WHEN** the command checks it
- **THEN** ITU-R BT.1702-3 and WCAG 2.3.1 fail, and each failure names the BT.1886 display

#### Scenario: Full-range Y'CbCr tagged code 5

- **GIVEN** the same file with the greys 235 and 255 and transfer code 5
- **WHEN** the command checks it
- **THEN** ITU-R BT.1702-3 and WCAG 2.3.1 fail, and each failure names the display with a gamma
  of 2.8

#### Scenario: Ofcom and ISO 9241-391 alone

- **WHEN** the command checks a file tagged code 4 under Ofcom and ISO 9241-391 only
- **THEN** it measures the file once and the summary does not say it was measured on two displays

### Requirement: The summary names the display of each failure

For a file measured on two displays, the summary SHALL say in a note "Measured on the display the
file states, a gamma of 2.2, and on the BT.1886 display of a television; a rule set fails when
either fails." (with 2.8 for code 5), and each failure it shows SHALL say after its kind on which
display it was measured, for example "luminance flashes on a display with a gamma of 2.2". The
words of a file measured on one display SHALL not change.

#### Scenario: A flash the stated display alone counts

- **WHEN** the command checks an animated PNG with a `cICP` chunk of code 4 that flashes between
  black and the grey 94
- **THEN** the WCAG 2.3.1 row reads "luminance flashes on a display with a gamma of 2.2" before
  the values, and no row names the BT.1886 display
