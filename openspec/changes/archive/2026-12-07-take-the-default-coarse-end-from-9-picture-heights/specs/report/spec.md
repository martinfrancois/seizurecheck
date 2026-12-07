## MODIFIED Requirements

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
  of 9.9375 and 20 pixels are 6.070 and 3.016 cycles per degree from the nearest distance and
  17.071 and 8.482 from the farthest
- **THEN** the JSON report gives the four figures, the farthest as
  `cycles_per_degree_from_farthest`
- **AND** the HTML report says "3.02 to 6.07 cycles per degree from the nearest viewing
  distance, 8.48 to 17.07 from the farthest"

#### Scenario: One figure under a stated viewing condition

- **WHEN** a pattern fails under a stated viewing condition
- **THEN** `cycles_per_degree_from_farthest` is null and the HTML report gives one figure in
  cycles per degree

#### Scenario: Periods that do not fit the viewing condition

- **WHEN** a stripe period of a pattern failure lacks the figure from the farthest distance
  under the default viewing condition, or gives one under a stated viewing condition
- **THEN** the report is refused

### Requirement: Viewing condition recorded

The report SHALL record the viewing condition and whether the user stated it or seizurecheck used its
default. A default condition SHALL carry the values it assumes: the display size in CSS pixels
and the nearest and the farthest viewing distance for patterns in picture heights. A stated
condition SHALL carry the screen's width and height and the viewing distance in millimetres.

#### Scenario: No viewing condition was stated

- **WHEN** the user stated no viewing condition
- **THEN** the report records the source `default`, a display of 1920 x 1080 CSS pixels, a
  nearest pattern viewing distance of 3.2 picture heights and a farthest one of 9

#### Scenario: The user stated a viewing condition

- **WHEN** the user stated a screen of 1,210 x 680 mm seen from 2,500 mm
- **THEN** the report records the source `stated` with those three values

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
  seen from 3.2 to 9 picture heights

#### Scenario: Stated viewing condition

- **WHEN** the user stated a screen of 1,210 x 680 mm seen from 2,500 mm
- **THEN** the report shows those values and no viewing-condition warning
