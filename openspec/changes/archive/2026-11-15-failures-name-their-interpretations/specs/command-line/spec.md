# Spec Delta

## ADDED Requirements

### Requirement: The summary says what the lenient readings do

Under each failure the summary SHALL say which evaluated lenient reading removes it alone, or that
the evaluated readings remove it together, or that it remains under every evaluated reading and
which readings seizurecheck does not evaluate for it. Under each failing rule set it SHALL say whether
the video would pass under the lenient readings seizurecheck evaluates.

#### Scenario: Ofcom's nine frames at 30 frames per second

- **WHEN** a video fails Ofcom only because its leading edges are 9 frames apart at 30 frames per
  second
- **THEN** each failure says it rests on `nine-frames-are-360-ms` alone, and the rule set says the
  video would pass under the lenient readings seizurecheck evaluates

### Requirement: The decoder's interpretations are not evaluated

The command SHALL class each interpretation of the decoder as not evaluated, but
`one-of-several-video-streams`, which has no reading to test, and every failure that remains
SHALL name them.

#### Scenario: A failure that remains

- **WHEN** a failure remains under every evaluated reading of a video the decoder read with an
  interpretation
- **THEN** its readings not evaluated include that interpretation
