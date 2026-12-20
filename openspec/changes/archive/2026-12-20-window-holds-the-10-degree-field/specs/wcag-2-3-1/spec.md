## MODIFIED Requirements

### Requirement: The flash area may cover no more than 25% of any window of 341 by 256 CSS pixels

Under WCAG 2.2, definition of general flash and red flash thresholds with its note 1, the rule
set SHALL fail at a frame when the flash area that a window holds is more than 25% of the 10
degree field of view the window stands for, at any position. Exactly 25% passes. Under the
default viewing condition the field is 341 by 256 CSS pixels, scaled to the frame. The failure SHALL name the clause
"general flash and red flash thresholds".

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 21,824 pixels inside one window of 341 by 256 pixels have seven transitions within one
  second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 21,825 pixels inside one window change together in seven transitions within one second
- **THEN** the rule set fails

#### Scenario: The same area spread over two windows

- **WHEN** two blocks of 21,824 pixels each, 800 columns apart, have seven transitions within one
  second
- **THEN** the rule set passes, because no window holds more than 21,824 of them

#### Scenario: An area that passes on the whole frame

- **WHEN** 43,264 pixels in one block of a 1920 by 1080 frame change together in seven transitions within one
  second, 2.1% of the frame
- **THEN** the rule set fails, and ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass

### Requirement: The red flash area may cover no more than 25% of any window of 341 by 256 CSS pixels

The rule set SHALL fail at a frame when the red flash area that a window holds is more than 25%
of the field of the window that its luminance flash area is measured in, at any position. Exactly 25% passes. The exception for
fine, balanced patterns SHALL apply to red transitions as it does to luminance transitions,
because the text excepts such patterns from both thresholds.

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 21,824 pixels inside one window of 341 by 256 pixels have seven red transitions
  within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 21,825 pixels inside one window change together in seven red transitions within one second
- **THEN** the rule set fails with a red flash failure that names the window

#### Scenario: A fine checkerboard of grey and red

- **WHEN** a checkerboard of grey 127 and the red primary with squares of 2 pixels over a 1920
  by 1080 frame swaps its colours seven times within one second
- **THEN** the rule set passes, and ITU-R BT.1702-3 fails
- **AND** with squares of 4 pixels the rule set fails
