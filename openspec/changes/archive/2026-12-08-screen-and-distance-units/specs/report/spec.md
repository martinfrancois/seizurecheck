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
  nearest pattern viewing distance of 3.2 picture heights and a farthest one of 9

#### Scenario: The user stated a viewing condition

- **WHEN** the user stated a screen of `121x68cm` seen from `2.5m`
- **THEN** the report records the source `stated`, the screen `121x68cm`, no diagonal, a picture
  of 1,210 by 680 mm, the distance `2.5m` and 2,500 mm

#### Scenario: The user stated a diagonal

- **WHEN** the user stated a screen of `23in` seen from `71cm` for a 16:9 video
- **THEN** the report records the screen `23in`, a diagonal of 584.2 mm, a picture of 509.175 by
  286.411 mm, the distance `71cm` and 710 mm

## ADDED Requirements

### Requirement: A stated viewing condition in words

The HTML report and the summary SHALL give each stated value as the user gave it and, where it
was given in another unit than `mm` or as a diagonal, in millimetres to a tenth (ADR 0369).

#### Scenario: A width and height in centimetres

- **WHEN** the user stated a screen of `121x68cm` seen from `2.5m`
- **THEN** the HTML report reads "a screen of 121x68cm (1210×680 mm), seen from 2.5m (2500 mm), as
  you stated"

#### Scenario: A diagonal in inches

- **WHEN** the user stated a screen of `23in` seen from `71cm` for a 16:9 video
- **THEN** the summary reads "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm), as you
  stated"
