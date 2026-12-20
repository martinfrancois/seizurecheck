## MODIFIED Requirements

### Requirement: A file that states a display gamma is also measured on a television

The command SHALL measure the frames of a file that states a display gamma of 2.2 or 2.8 a second
time, given the transfer function of SDR video, under the rule sets whose photometric model of SDR
video differs from their model of the stated display. A rule set SHALL fail when either
measurement fails. When the command measures fields, it SHALL use the same distinct displays for
the fields as for the frames of each rule set. This is recorded in ADR 0433 and ADR 0459.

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

#### Scenario: Identical frames with a flash between their fields

- **GIVEN** fifteen identical interlaced pictures at five frames per second whose two fields
  show full-range greys 232 and 255 with transfer code 4, or 235 and 255 with code 5
- **WHEN** the command checks the file
- **THEN** ITU-R BT.1702-3 and WCAG 2.3.1 fail on the fields, on BT.1886 alone for code 4
  and on gamma 2.8 alone for code 5
- **AND** under the stated-display reading alone, code 4 passes and code 5 fails
