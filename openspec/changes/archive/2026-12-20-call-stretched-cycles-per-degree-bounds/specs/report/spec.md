## MODIFIED Requirements

### Requirement: A pattern failure says what the pattern check found

A pattern failure SHALL also give when the pattern came on screen, its shortest and longest
stripe period, and its pixels with even stripes. Each stripe period SHALL be given in pixels and
in cycles per degree. Under the default viewing condition and under a size shown at it SHALL give
the cycles per degree from the nearest and from the farthest default viewing distance, and under
a stated viewing condition from the stated distance alone.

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

## ADDED Requirements

### Requirement: The cycles per degree of a stretched picture are called bounds

Under a size shown at of another shape than the frame, which the page stretches, the HTML report
SHALL say that the cycles per degree of a stripe period are bounds: the stripes have at least the
figures from the nearest distance and at most those from the farthest, whatever their direction.

#### Scenario: Bounds on a stretched picture

- **WHEN** a report of a 1920 by 1080 video shown at 960 by 1080 CSS pixels holds a pattern
  failure whose periods are 2.83 to 5.69 cycles per degree from the nearest distance and 16.96
  to 34.14 from the farthest
- **THEN** the HTML report gives these figures and adds "The page stretches the picture, so
  these figures are bounds: the stripes have at least the first ones and at most the second,
  whatever their direction"
- **AND** shown at 1920 by 1080 CSS pixels it gives the figures without that sentence
