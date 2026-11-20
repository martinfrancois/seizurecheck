## ADDED Requirements

### Requirement: Bound the concurrent area of successive bursts

For the sampled count, check the whole counting second and the lookback of its admitted sampled transitions of the
measured kind. If all RGB changes anywhere in the picture fit in two successive rectangles
each within the field area limit, the count SHALL be zero. An admitted luminance change from
an extreme other than the preceding sample SHALL retain the per-pixel luminance reading for
its counting second. See ADR 0282.

#### Scenario: Separate small bursts

- **WHEN** adjacent 12 by 12 patches in a 34 by 25 field change seven times each at 120 fps,
  first one patch and then the other, with an immediate handoff or 56 still pictures between them
- **THEN** the patches pass the area check

#### Scenario: Concurrent patches change in opposite directions

- **WHEN** the same two coarse patches make seven qualifying changes together in opposite directions
- **THEN** their 288 pixels exceed a quarter of the 850-pixel field and the analyzer reports a failure

#### Scenario: Exactly a quarter

- **WHEN** all the RGB changes in each interval occupy a rectangle of exactly one quarter of the field
- **THEN** the area bound applies

#### Scenario: A pixel over a quarter

- **WHEN** a coarse rectangle one pixel over a quarter makes seven qualifying changes in one second
- **THEN** the pixels exceed the area limit and the analyzer reports a failure

#### Scenario: The first step of a gradual rise leaves the counting second

- **WHEN** two patches share the first step of their initial rise, complete their rises
  separately and each accumulate seven runs whose count still needs the shared step
- **THEN** expiry of that first picture from the counting second preserves the overlapping area

## MODIFIED Requirements

### Requirement: The flash area may cover no more than 25% of any window of 341 by 256 CSS pixels

Under WCAG 2.2, definition of general flash and red flash thresholds with its note 1, the rule
set SHALL fail at a frame when the flash area is more than 25% of a window that stands for a 10
degree field of view, at any position. Exactly 25% passes. Under the default viewing condition
the window is 341 by 256 CSS pixels, scaled to the frame. The failure SHALL name the clause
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

The rule set SHALL fail at a frame when the red flash area is more than 25% of the window that
its luminance flash area is measured in, at any position. Exactly 25% passes. The exception for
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
