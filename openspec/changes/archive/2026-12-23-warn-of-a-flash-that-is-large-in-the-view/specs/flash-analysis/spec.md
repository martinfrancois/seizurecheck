## ADDED Requirements

### Requirement: A flash within the area limit that is large in the view draws a warning

A rule set whose area limit is a share of the whole frame SHALL warn of the frames whose flash area is
within that limit and covers more than 0.006 sr of the view, for luminance and for red flashes. Such
frames at most a second apart SHALL make one warning with the largest area among them, unless a flash
failure or a relaxed tier warning lies between. The verdict SHALL NOT change. Refer to ADR 0533
(`docs/adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md`).

#### Scenario: A tenth of the frame

- **WHEN** 10% of a 16:9 frame flash between black and white five times a second
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline pass and warn of it

#### Scenario: Flashing that goes on within a second

- **WHEN** 10% of the frame flash for a while, and again so that the count is over the limit exactly
  one second after it was last over it
- **THEN** each of these rule sets gives one warning from the first to the last of these frames

### Requirement: The solid angle takes the stated screen or the nearest usual one

The solid angle SHALL be the area on the screen over the square of the viewing distance: the stated
screen and distance, or by default a display of 1920 by 1080 CSS pixels that the video fills as far as
its shape allows, seen from 3 picture heights. For a stated range the distance SHALL be the nearest.
At a stated size shown at, that size SHALL be seen from the default distance in CSS pixels.

#### Scenario: The television of the quarter

- **WHEN** the same video is checked for a 4:3 screen of 20 inches at 7 picture heights
- **THEN** the four rule sets pass without this warning

#### Scenario: A range of distances

- **WHEN** a flash covers more than 0.006 sr from the nearest distance of a stated range and less from
  the farthest
- **THEN** the four rule sets warn as they do from the nearest distance alone

#### Scenario: Both sides of the limit

- **WHEN** 437 of the 14,400 pixels of a 160 by 90 frame flash, and in another video 438 do
- **THEN** the first draws no warning and the second draws it

### Requirement: No warning of a large flash beside a stronger finding

A warning of a flash that is large in the view SHALL be left out when its frames overlap or touch a
flash failure or a warning of the relaxed tier, and when they overlap one of another display or of the
fields of the same file. In a time range, a use of the relaxed tier that broke its limit outside the
range SHALL leave it out too. A rule set that measures a window SHALL NOT give it.

#### Scenario: Flashing that also fails

- **WHEN** 10% of the frame flash, and within the same second 30% do
- **THEN** the rule set fails and does not warn of the smaller area just before the failure

#### Scenario: Over the area limit on one display only

- **WHEN** a flash of a file measured on two displays fails on one and is large in the view within the
  area limit on the other
- **THEN** the rule set fails and does not warn of the large flash at that time

#### Scenario: A failure that a range leaves out

- **WHEN** 30% of the frame flash too fast for the relaxed tier, and a range begins after the failure
- **THEN** the NHK/JBA guideline passes the range without a warning of a flash within the area limit

#### Scenario: A rule set that measures a window

- **WHEN** 10% of the frame flash five times a second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal give no such warning
