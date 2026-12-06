# Spec Delta

## MODIFIED Requirements

### Requirement: The synthetic set gives its expected verdicts

Every test of `docs/research/data/pattern-synthetic-set.json` SHALL give its expected verdict
under each rule set seizurecheck checks, and raise the warnings the test names.

#### Scenario: The synthetic set

- **WHEN** each of the 118 tests of the set is analysed against ITU-R BT.1702-3, Ofcom, ISO
  9241-391 and the NHK/JBA guideline
- **THEN** every verdict is the one the set expects, and every warning the set names is raised

### Requirement: A pattern counts once it has been on screen for half a second

A pattern pixel SHALL count once the frame that shows it ends 0.5 s or more after the first frame
that showed it there, on exact timestamps. A frame SHALL end where the next one begins, and the
last frame after the time between the last two frames. An absence shorter than 0.5 s SHALL keep
the pixel's first frame and make it a flashing pattern.

#### Scenario: One frame short of half a second at each frame rate

- **WHEN** stripes over 50.4% of the frame are shown for 11 frames at 24 frames per second, 12 at
  25, 14 at 30,000/1,001, 24 at 50 or 29 at 60, then black
- **THEN** the video passes, with the warning for a short pattern under ITU-R BT.1702-3, Ofcom
  and the NHK/JBA guideline

#### Scenario: The first frame at or over half a second

- **WHEN** the same stripes are shown for 12 frames at 24 frames per second, 13 at 25, 15 at
  30,000/1,001, 25 at 50 or 30 at 60
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline,
  with no warning

### Requirement: A pattern failure

A pattern failure SHALL be one unbroken span of frames at which a pattern of one kind, stationary
or changing, is over its limit. It SHALL hold the clause, whether the clause is a recommendation,
the first and last frame, the onset, the largest area with the frame's pixels and the limit, the
bounds, the most stripe pairs, the shortest and longest period in pixels and in cycles per
degree, and the pixels with even periods. A rule set SHALL fail when it has a pattern failure.

#### Scenario: Still stripes over the whole frame

- **WHEN** still upright stripes with a period of 20 pixels fill the frame for 16 frames at 30
  frames per second
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline each fail with one
  stationary pattern failure, only the one of ISO 9241-391 says its clause is a recommendation,
  and WCAG 2.3.1 and the Trace proposal pass with none

### Requirement: Rule sets with equal parameters share the work

Rule sets whose pattern parameters are equal SHALL share one pass of the pattern check, and the
result of a rule set SHALL be the same alone as together with others. The pattern check SHALL
read the luminance the flash check reads and change no flash result.

#### Scenario: Flash results on Trace's test media

- **WHEN** Trace's test media are analysed against the six rule sets
- **THEN** the digests of their flash results are those from before the pattern check
