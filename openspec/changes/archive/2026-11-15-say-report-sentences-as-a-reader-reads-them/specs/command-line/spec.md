# Spec Delta

## MODIFIED Requirements

### Requirement: Each finding in the summary

Under a rule set the summary SHALL give each failure with its kind, time span, clause, the limit
it breaks where that is not the flash limit, the limit on scene changes or the area limit of a
pattern, its measurements and its area against their limits, what the pattern check found for a
pattern failure, and whether its clause is a recommendation. It SHALL give each warning with its
kind, time span, clause and area. Both SHALL be in the words of the HTML report.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA line says "pass"
- **AND** a line under it gives the warning of the relaxed tier with its time span, "rule 1 (3)"
  and 100% of the frame against the limit of 25%

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** a video at 8 frames per second flashes 4 times per second over the whole frame with a
  change within the relaxed tier, and later 4 times per second over half of the frame with a
  change above 40 cd/m2, and is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA line says "fail"
- **AND** the warning of the relaxed tier says that the flashing in its time span stays within the
  limits only under the tier of this rule set that allows more flashes for a short time, and not
  that the video passes

#### Scenario: Scene changes

- **WHEN** a video fails the NHK/JBA guideline on scene changes of the whole frame
- **THEN** the failure's line gives the count against the limit of 3 and "100% of the frame (80%
  or more makes a frame a scene change)"
- **AND** it does not say "Limit: scene changes"

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give the viewing condition where a verdict depends on it,
what about the file the verdicts do not cover, such as other video streams, the interpretations
the verdicts relied on, each with its identifier and record, the evidence notes of the failing
rule sets under a heading that names those rule sets, and what seizurecheck does not check yet.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked
- **THEN** the summary says that seizurecheck does not check flashes on a moving object yet, so a
  pass says nothing about them

#### Scenario: An interlaced file

- **WHEN** a video whose frames hold two interlaced fields is checked
- **THEN** the same sentence also names flashes between the two fields of an interlaced frame

#### Scenario: The evidence notes

- **WHEN** a video fails ITU-R BT.1702-3 on luminance flashes alone
- **THEN** the evidence notes, such as the one on the red distance, come under the heading
  "Evidence behind the limits of the rule sets that fail:"

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen-mm <width>x<height>` together
with `--viewing-distance-mm <distance>`, in whole millimetres above 0, and SHALL end the run with
exit code 2 before any file is read for anything else. Without both, the summary SHALL say which
rule sets relied on the default, which display it assumes, and how to state the real screen and
distance. A rule set relies on the default when it has a window or a pattern rule. Refer to ADR
0021 and ADR 0070.

#### Scenario: A stated screen

- **WHEN** a user runs `seizurecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4`
- **THEN** the reports record a stated viewing condition of 509 by 286 mm seen from 711 mm
- **AND** the summary holds no viewing-condition warning

#### Scenario: The default

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen
- **THEN** the summary says that the WCAG verdict assumed a display of 1920 by 1080 CSS pixels and
  names `--screen-mm` and `--viewing-distance-mm`

#### Scenario: A rule set with a pattern rule

- **WHEN** a user checks a video under ITU-R BT.1702-3 alone without stating a screen
- **THEN** the summary says that the verdicts of ITU-R BT.1702-3 assume the default viewing
  condition

#### Scenario: A screen without a distance

- **WHEN** a user runs `seizurecheck --screen-mm 509x286 video.mp4`
- **THEN** the exit code is 2

### Requirement: The summary says what the lenient readings do

Under each failure the summary SHALL say which evaluated lenient reading removes it alone, or that
the evaluated readings remove it together, or that it remains under every evaluated reading and
which readings seizurecheck does not evaluate for it. It SHALL name each interpretation by the reading
seizurecheck applies, with its identifier in parentheses. Under each failing rule set it SHALL say
whether the video would pass under the lenient readings seizurecheck evaluates.

#### Scenario: Ofcom's nine frames at 30 frames per second

- **WHEN** a video fails Ofcom only because its leading edges are 9 frames apart at 30 frames per
  second
- **THEN** each failure says it rests on one interpretation alone, "the 9 frames are 360 ms, 9
  frames at 25 frames per second (nine-frames-are-360-ms)", and the rule set says the video would
  pass under the lenient readings seizurecheck evaluates
