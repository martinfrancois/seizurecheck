## ADDED Requirements

### Requirement: A size shown at recorded

Under a size shown at, the JSON report's `viewing_condition` SHALL have `source` `shown_at`,
`shown_width_css_px`, `shown_height_css_px`, `pattern_nearest_viewing_distance_css_px` and
`pattern_farthest_viewing_distance_css_px`, and the HTML report SHALL name the size as stated.
Refer to ADR 0370.

#### Scenario: A full-screen viewport

- **WHEN** a user runs `seizurecheck --shown-at 2560x1440px --json - video.mp4`
- **THEN** `viewing_condition` is `{"source": "shown_at", "shown_width_css_px": 2560,
  "shown_height_css_px": 1440, "pattern_nearest_viewing_distance_css_px": 3456,
  "pattern_farthest_viewing_distance_css_px": 9720}`

## MODIFIED Requirements

### Requirement: The window of a rule set

Each rule set's entry SHALL give the size in pixels of the frame of the window its area limit was
measured in, and no window for a rule set that measures the whole frame.

#### Scenario: WCAG under the default viewing condition

- **WHEN** a 1920 by 1080 video is analysed under WCAG 2.3.1 without a stated screen or a size
  shown at
- **THEN** the entry gives a window of 341 by 256 pixels

#### Scenario: A rule set on the whole frame

- **WHEN** a report holds an ITU-R BT.1702-3 entry
- **THEN** the entry gives no window
