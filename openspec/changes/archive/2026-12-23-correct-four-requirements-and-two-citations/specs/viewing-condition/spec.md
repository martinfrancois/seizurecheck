## MODIFIED Requirements

### Requirement: A window larger than the frame keeps its size for the limit

When a window is wider or higher than the frame, the flash area SHALL be measured on the part of
the window that the frame fills, and the area limit SHALL stay a share of the whole 10 degree
field. This is recorded in ADR 0070 and ADR 0444.

#### Scenario: A strip of 100 by 1080 pixels under the default viewing condition

- **WHEN** 21,824 pixels of the strip have seven transitions within one second
- **THEN** WCAG 2.3.1 passes, and with 21,825 pixels it fails

#### Scenario: A frame that fills less than a quarter of the window

- **WHEN** the whole strip flashes
- **THEN** the Trace Center 2024 proposal passes, because its window holds 41,600 pixels of the
  strip and a quarter of the field is 43,264
- **AND** every other rule set fails

#### Scenario: A field larger than the frame under a stated viewing condition

- **WHEN** a frame of 320 by 180 pixels is analysed for a screen of 509 by 286 mm seen from
  4000 mm, where the main fields are 439.3 by 329.5 and 390.4 by 390.4 pixels and the extra
  windows are 346 by 441 for both rule sets and 441 by 346 for the Trace Center 2024 proposal
- **THEN** WCAG 2.3.1 passes a flash area of 36,191 pixels and fails 36,192
- **AND** the Trace Center 2024 proposal passes 38,100 pixels in step and fails 38,101
