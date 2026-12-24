## ADDED Requirements

### Requirement: A stated range of distances recorded

For a stated range of distances the report SHALL record the nearest distance as
`viewing_distance_mm` and the farthest as `farthest_viewing_distance_mm`, which SHALL be null for one
distance.

#### Scenario: The user stated a range of distances

- **WHEN** the user stated a screen of `509x286mm` seen from `50cm..1.5m`
- **THEN** the report records the distance `50cm..1.5m`, `viewing_distance_mm` 500 and
  `farthest_viewing_distance_mm` 1500

#### Scenario: One distance has no farthest

- **WHEN** the user stated a screen of `121x68cm` seen from `2.5m`
- **THEN** `farthest_viewing_distance_mm` is null

## MODIFIED Requirements

### Requirement: A pattern failure says what the pattern check found

A pattern failure SHALL give the onset, pixels with even stripes and shortest and longest
stripe periods. Each period SHALL give pixels and cycles per degree at the fine end
(`cycles_per_degree`) and coarse end (`cycles_per_degree_at_coarse_end`). By default and at
a size shown at, these SHALL use the nearest and farthest default distances respectively.
A stated screen SHALL use its distance or the ends of its range, with the coarse figure null for a
width and height seen from one distance.

#### Scenario: What the pattern check found

- **WHEN** a stationary pattern of upright stripes with a period of 10 pixels fails
- **THEN** the failure gives the stripe period of 10 pixels as its shortest and its longest, the
  pixels with even stripes, and when the pattern came on screen

#### Scenario: Two figures under the default viewing condition

- **WHEN** a report under the default viewing condition holds a pattern failure whose periods
  of 9.9375 and 20 pixels are 5.690 and 2.827 cycles per degree from the nearest distance and
  17.071 and 8.482 from the farthest
- **THEN** the JSON report gives the four figures, the farthest as
  `cycles_per_degree_at_coarse_end`
- **AND** the HTML report says "2.83 to 5.69 cycles per degree from the nearest viewing
  distance, 8.48 to 17.07 from the farthest"

#### Scenario: Two figures on a screen stated by its diagonal

- **GIVEN** a screen stated by its diagonal
- **WHEN** the report gives a stripe period
- **THEN** the fine figure uses the picture of the video's shape at that diagonal
- **AND** the coarse figure uses the video fitted to a 16:9 screen of the same diagonal turned
  the other way

#### Scenario: A diagonal of 24 inches

- **WHEN** a 640 by 360 video with stripes of 10 pixels a pair is checked with
  `--screen 24in --distance 70cm`
- **THEN** the JSON report gives 1.472 cycles per degree and 2.616 as
  `cycles_per_degree_at_coarse_end`
- **AND** the HTML report says "1.47 cycles per degree on the picture of the video's shape,
  2.62 on a 16:9 screen turned the other way"

#### Scenario: One figure for a screen stated by width and height

- **WHEN** a pattern fails for a screen stated by its width and height, seen from one distance
- **THEN** `cycles_per_degree_at_coarse_end` is null and the HTML report gives one figure in
  cycles per degree

#### Scenario: Periods that do not fit the viewing condition

- **WHEN** a stripe period of a pattern failure lacks the figure at the coarse end under the
  default viewing condition, at a size shown at or for a screen stated by its diagonal, or gives
  one for a screen stated by its width and height
- **THEN** the report is refused

#### Scenario: Two figures over a range of distances

- **WHEN** a 640 by 360 video with stripes of 10 pixels a pair is checked with
  `--screen 480x270mm --distance 500mm..864mm`
- **THEN** the HTML report says "1.16 cycles per degree from the nearest viewing distance, 2.01
  from the farthest"
- **AND** with `--screen 24in --distance 35cm..70cm` it says "0.74 cycles per degree from the
  nearest viewing distance on the picture of the video's shape, 2.62 from the farthest distance on
  a 16:9 screen turned the other way"
