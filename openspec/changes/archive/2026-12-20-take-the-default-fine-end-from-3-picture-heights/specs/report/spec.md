## MODIFIED Requirements

### Requirement: Viewing condition recorded

The report SHALL record the viewing condition and whether the user stated it or seizurecheck used its
default. A default condition SHALL carry the values it assumes: the display size in CSS pixels
and the nearest and the farthest viewing distance for patterns in picture heights. A stated
condition SHALL carry the screen and the distance in the user's units and numbers, the diagonal
in millimetres when given, and the picture's width and height and the distance in millimetres to
the micrometre.

#### Scenario: No viewing condition was stated

- **WHEN** the user stated no viewing condition
- **THEN** the report records the source `default`, a display of 1920 x 1080 CSS pixels, a
  nearest pattern viewing distance of 3 picture heights and a farthest one of 9

#### Scenario: The user stated a viewing condition

- **WHEN** the user stated a screen of `121x68cm` seen from `2.5m`
- **THEN** the report records the source `stated`, the screen `121x68cm`, no diagonal, a picture
  of 1,210 by 680 mm, the distance `2.5m` and 2,500 mm

#### Scenario: The user stated a diagonal

- **WHEN** the user stated a screen of `23in` seen from `71cm` for a 16:9 video
- **THEN** the report records the screen `23in`, a diagonal of 584.2 mm, a picture of 509.175 by
  286.411 mm, the distance `71cm` and 710 mm

### Requirement: Viewing-condition warning

When the viewing condition is the default, the HTML report SHALL say on its first screen which
display and viewing distances the verdicts assume and that stating the real screen and distance
gives verdicts for that viewing condition. When the user stated the viewing condition, the report SHALL show
it without the warning. Refer to ADR 0021
(`docs/adr/0021-viewing-condition-default-with-override.md`) and ADR 0339
(`docs/adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md`).

#### Scenario: Default viewing condition

- **WHEN** the user stated no viewing condition
- **THEN** the report warns that the verdicts assume a 1920 x 1080 CSS-pixel display and patterns
  seen from 3 to 9 picture heights

#### Scenario: Stated viewing condition

- **WHEN** the user stated a screen of 1,210 x 680 mm seen from 2,500 mm
- **THEN** the report shows those values and no viewing-condition warning

### Requirement: A size shown at recorded

Under a size shown at, the JSON report's `viewing_condition` SHALL have `source` `shown_at`,
`shown_width_css_px`, `shown_height_css_px`, `pattern_nearest_viewing_distance_css_px` and
`pattern_farthest_viewing_distance_css_px`, and the HTML report SHALL name the size as stated.
Refer to ADR 0370.

#### Scenario: A full-screen viewport

- **WHEN** a user runs `seizurecheck --shown-at 2560x1440px --json - video.mp4`
- **THEN** `viewing_condition` is `{"source": "shown_at", "shown_width_css_px": 2560,
  "shown_height_css_px": 1440, "pattern_nearest_viewing_distance_css_px": 3240,
  "pattern_farthest_viewing_distance_css_px": 9720}`

### Requirement: A pattern failure says what the pattern check found

A pattern failure SHALL also give when the pattern came on screen, its shortest and longest
stripe period, and its pixels with even stripes. Each stripe period SHALL be given in pixels and
in cycles per degree. Under the default viewing condition it SHALL give the cycles per degree
from the nearest and from the farthest default viewing distance, and under a stated viewing
condition from the stated distance alone.

#### Scenario: What the pattern check found

- **WHEN** a stationary pattern of upright stripes with a period of 10 pixels fails
- **THEN** the failure gives the stripe period of 10 pixels as its shortest and its longest, the
  pixels with even stripes, and when the pattern came on screen

#### Scenario: Two figures under the default viewing condition

- **WHEN** a report under the default viewing condition holds a pattern failure whose periods
  of 9.9375 and 20 pixels are 5.690 and 2.827 cycles per degree from the nearest distance and
  17.071 and 8.482 from the farthest
- **THEN** the JSON report gives the four figures, the farthest as
  `cycles_per_degree_from_farthest`
- **AND** the HTML report says "2.83 to 5.69 cycles per degree from the nearest viewing
  distance, 8.48 to 17.07 from the farthest"

#### Scenario: One figure under a stated viewing condition

- **WHEN** a pattern fails under a stated viewing condition
- **THEN** `cycles_per_degree_from_farthest` is null and the HTML report gives one figure in
  cycles per degree

#### Scenario: Periods that do not fit the viewing condition

- **WHEN** a stripe period of a pattern failure lacks the figure from the farthest distance
  under the default viewing condition, or gives one under a stated viewing condition
- **THEN** the report is refused
