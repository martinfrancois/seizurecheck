## ADDED Requirements

### Requirement: A stated distance can be a range

A stated screen SHALL be seen from one distance or from a range, given by its nearest and its
farthest distance. A range whose farthest distance is not longer than its nearest SHALL be refused.
Refer to ADR 0590.

#### Scenario: Ends that are no range

- **WHEN** a range is stated from 500 mm to 500 mm or to 499 mm
- **THEN** it is refused as a range whose farthest distance is not longer than its nearest

### Requirement: Flash windows from both ends of a range

Under a range of distances WCAG 2.3.1 and the Trace Center 2024 proposal SHALL measure every window
of a stated screen from the nearest distance and every one from the farthest, and a frame SHALL
fail when it fails in any of them. Each window SHALL take its angles from its own distance. No
window SHALL be measured from a distance between the two.
This is an interpretation, recorded in ADR 0590.

#### Scenario: Fine bars that fail from the farthest distance

- **WHEN** bars of 3 pixels reverse seven times in a quarter of a second over a 1000 by 1000 frame
  shown on 1000 by 1000 mm, checked over the range from 1800 to 2600 mm
- **THEN** WCAG 2.3.1 fails, as it does from 2600 mm alone, though it passes from 1800 mm alone

#### Scenario: The windows of both ends

- **WHEN** a 1000 by 1000 frame is analysed for a screen of 1000 by 1000 mm seen from 2 m to 4 m
- **THEN** WCAG 2.3.1 measures windows of 349 by 262, 275 by 350, 698 by 524 and 550 by 700 pixels
- **AND** each result with a window names the interpretation
  `flash-windows-from-both-ends-of-a-range`

#### Scenario: A flash that only the farthest end fails

- **WHEN** two columns of 65 pixels, 288 pixels apart, flash over the whole height of that frame
  with seven transitions within a quarter of a second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal pass from 2000 mm and fail from 2400 mm
- **AND** both fail over the range from 2000 to 2400 mm

#### Scenario: A flash that only a distance between the ends fails

- **WHEN** the same video is analysed over the range from 2000 to 4000 mm
- **THEN** both rule sets pass, because neither end fails
