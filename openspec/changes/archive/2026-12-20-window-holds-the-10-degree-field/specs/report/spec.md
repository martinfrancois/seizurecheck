## MODIFIED Requirements

### Requirement: The window of a rule set

Each rule set's entry SHALL give the size in pixels of the frame of the window its area limit was
measured in, with the whole pixels of the 10 degree field the window holds, and no window for a
rule set that measures the whole frame. The limit of an area in the window SHALL be the rule's
share of the field, given as a share of the window's pixels. The HTML report SHALL give the
window's size and the field's pixels.

#### Scenario: WCAG under the default viewing condition

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 without a stated screen or a size
  shown at
- **THEN** the entry gives a window of 341 by 256 pixels that holds a field of 87,296 pixels
- **AND** the HTML report says "Window of the area limit: 341 x 256 pixels of the frame, holding
  a 10 degree field of 87,296 pixels that the limit is a share of."

#### Scenario: A window larger than its field

- **WHEN** a 64 by 36 video flashes in every pixel under WCAG 2.3.1 without a stated screen or a
  size shown at, so that the field is 11.37 by 8.53 pixels, 96.996 in all
- **THEN** the entry gives a window of 12 by 9 pixels that holds a field of 96 pixels
- **AND** the failure's area is 100% of the window's 108 pixels against a limit of 24 of them,
  and the summary reads "100% of a 12×9 px window (max 22.222222%)"

#### Scenario: A rule set on the whole frame

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry gives no window
