# Spec Delta

## MODIFIED Requirements

### Requirement: Rule sets with equal limits share their work

The analysis core SHALL measure luminance and the saturated-red flag once per photometric model.
It SHALL find luminance transitions once per photometric model, critical difference, lookback
and motion test, and red transitions once per photometric model, chromaticity distance, lookback
and motion test. It SHALL join pixels to flashing patches once per such detection of luminance
transitions and join. It SHALL count once per such detection, join, transition limit, merge
interval and admission rule, in rings for the highest limit asked there. A relaxed tier and
scene changes are not shared. ADRs 0054 and 0123 record this.

#### Scenario: sRGB content under three rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** one photometry stage runs, and per kind of flash one detection stage and one counting
  stage

#### Scenario: SDR video under three rule sets

- **WHEN** SDR video at 30 frames per second is analysed against ITU-R BT.1702-3, Ofcom and
  ISO 9241-391
- **THEN** two photometry stages run, and per kind of flash two detection stages and two
  counting stages

#### Scenario: sRGB content under five rule sets

- **WHEN** sRGB content at 30 frames per second is analysed against the five rule sets other than
  the NHK/JBA guideline
- **THEN** one photometry stage runs, and per kind of flash two detection stages and three
  counting stages: WCAG 2.3.1 finds the same transitions as ITU-R BT.1702-3 and counts apart,
  and the Trace Center 2024 proposal has a critical difference and a chromaticity distance of
  its own

#### Scenario: SDR video under five rule sets

- **WHEN** SDR video at 30 frames per second is analysed against the five rule sets other than the
  NHK/JBA guideline
- **THEN** two photometry stages run, and per kind of flash three detection stages and four
  counting stages

#### Scenario: PQ or HLG content under five rule sets

- **WHEN** PQ or HLG content at 30 frames per second is analysed against the five rule sets other
  than the NHK/JBA guideline
- **THEN** one photometry stage runs, three detection stages of luminance transitions, one per
  contrast rule for bright states, and four counting stages
- **AND** two detection stages of red transitions and three counting stages

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on SDR content

- **WHEN** sRGB content or SDR video is analysed against ITU-R BT.1702-3 and the NHK/JBA
  guideline
- **THEN** one photometry stage runs, two detection stages and two counting stages for luminance
  transitions, and one detection stage and one counting stage for red transitions

#### Scenario: ITU-R BT.1702-3 and the NHK/JBA guideline on HDR content

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline, in
  either order
- **THEN** one photometry stage runs, one detection stage and one counting stage for luminance
  transitions, because the two have the same critical difference for HDR content and the same
  transition limit, and one detection stage and one counting stage for red transitions

#### Scenario: The NHK/JBA guideline next to the five others

- **WHEN** content at 30 frames per second is analysed against all six rule sets
- **THEN** on sRGB content and SDR video the NHK/JBA guideline adds one detection stage and one
  counting stage for luminance transitions to the stages of the five others, on PQ and HLG
  content no stage, and on any content no stage for photometry or for red transitions

## ADDED Requirements

### Requirement: Transitions of balanced motion are not counted

No standard gives a method for motion. ITU-R BT.1702-3 (11/2023), Annex 3 names motion
estimation and compensation as steps that keep panning and object motion out of the count. The
analysis core SHALL apply the motion test of a rule set to the luminance transitions and to the
red transitions of each frame, each on their own, after detection and before the rule set's
admission rule. The motion box of the six rule sets SHALL be a square of 128 pixels on a frame
of 1920 by 1080 pixels. Its side SHALL scale with the frame as the windows of ADR 0049 do under
the default viewing condition, rounded down and at least 1 pixel, under every viewing condition,
and the box SHALL be clipped to the frame and take every position inside it. With `up` rising
and `down` falling transitions in a box, the box SHALL keep both directions when
`4 * (up + down) >= 3 * pixels of the box`. Otherwise it SHALL keep rising transitions when
`up > down` and `4 * (up - down) > up + down`, and falling transitions when `down > up` and
`4 * (down - up) > up + down`. A transition SHALL be kept when at least one box that holds its
pixel keeps its direction. Every other transition is balanced motion: it SHALL start no run and
extend none. This is recorded in ADR 0140.

The scenarios use frames of 480 by 270 pixels at 30 frames per second, where the motion box has
a side of 32 pixels, with dark at 0.2 cd/m2 and bright above 80 cd/m2.

#### Scenario: A pan across fine texture

- **WHEN** a texture of random dark and bright squares of 4 pixels moves 1, 2, 4 or 8 pixels a
  frame for 45 frames
- **THEN** all six rule sets pass

#### Scenario: A fast pan across texture half as wide as the box

- **WHEN** the squares are 16 pixels wide
- **THEN** all six rule sets pass at 2 pixels a frame
- **AND** at 8 pixels a frame every rule set but the Trace Center 2024 proposal fails

#### Scenario: A text crawl, a disc that crosses and camera shake

- **WHEN** lines of text 16 pixels apart move up 2 pixels a frame, or a bright disc with a
  radius of 30 pixels crosses the frame in 30 frames, or squares of 4 pixels jump 4 pixels to
  the side and back at every frame
- **THEN** all six rule sets pass

#### Scenario: Stripes that drift

- **WHEN** vertical stripes with a period of 16 pixels move 2, 4, 5 or 11 pixels a frame
- **THEN** all six rule sets pass
- **AND** at 6, 8 or 10 pixels a frame, from 3/8 to 5/8 of a period, all six fail

#### Scenario: Both sides of the balance limit

- **WHEN** in every period of 32 columns 10 columns change from dark to bright and back every
  two frames while 6 columns change the opposite way
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass
- **AND** with 11 columns against 6 they fail

#### Scenario: Both sides of the dense share

- **WHEN** in every period of 32 columns 11 columns change one way while 11 change the other
  way, every two frames
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass
- **AND** with 12 columns against 12, three quarters of every box, they fail

#### Scenario: Patterns that reverse in place

- **WHEN** a checkerboard with squares of 16 or 64 pixels, or stripes with a period of 16
  pixels, swap dark and bright every two frames
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 fail

#### Scenario: A flash on moving content

- **WHEN** the whole picture of a pan that passes gets brighter and darker again every two
  frames, or a rectangle of 54% of the frame flashes every two frames while it moves 4 pixels a
  frame, or drifting stripes go dark or swap dark and bright every two frames
- **THEN** all six rule sets fail

#### Scenario: New noise in every frame

- **WHEN** every frame shows new random dark and bright squares of 1 or 2 pixels
- **THEN** all six rule sets pass
- **AND** with squares of 4, 8 or 32 pixels, an eighth of the box and more, all six fail

#### Scenario: A frame narrower than the box

- **WHEN** a frame of 8 by 270 pixels has 2 columns that change one way and 2 that change the
  other way every two frames
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass
- **AND** with 3 columns against 1 they fail

#### Scenario: Red transitions

- **WHEN** a texture of saturated red and grey squares of 4 pixels moves 2 pixels a frame
- **THEN** all six rule sets pass
- **AND** when the red squares of that pan turn grey every two frames, all six fail

### Requirement: A flashing patch takes the pixels that moved with it

The standards limit the area that flashes at the same time. For ITU-R BT.1702-3, Ofcom, ISO
9241-391, the NHK/JBA guideline and WCAG 2.3.1 the analysis core SHALL, after the motion test,
call a position of the motion box a rising patch when `2 * (up - down) >= pixels of the box`
and a falling patch when `2 * (down - up) >= pixels of the box`, with `up` and `down` the
transitions the motion test kept. A pixel without a kept transition at that frame SHALL get a
rising transition when its luminance is higher than at the frame before and a rising patch
holds it, and a falling transition when it is lower and a falling patch holds it. Patches SHALL
be found before any pixel joins. A joined transition counts like any other. No pixel SHALL join
when the frame before is older than the lookback. Red transitions and the Trace Center 2024
proposal SHALL have no join. This is recorded in ADR 0141.

#### Scenario: Both sides of the share

- **WHEN** in the first 176 columns of a frame of 480 by 270 pixels 16 of every 32 columns flash
  between dark and bright every two frames, and the other 16 get brighter with them by less
  than any critical difference
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 fail with a flash area of 36.7% of the frame
- **AND** with 15 of every 32 columns they pass

#### Scenario: Pixels that stand still or move the other way

- **WHEN** the weak columns do not change, or get darker when the strong ones get bright
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass: the 16 strong columns are 20% of the
  frame

### Requirement: A result says when it dropped balanced motion or joined a flashing patch

A result SHALL list the interpretation `balanced-motion-is-not-counted` when the motion test
dropped a luminance or red transition of that rule set in the analysis, and
`a-flashing-patch-takes-the-pixels-that-moved-with-it` when a pixel joined a flashing patch.

#### Scenario: A pan

- **WHEN** a texture of squares of 4 pixels moves 2 pixels a frame
- **THEN** the result of each of the six rule sets lists `balanced-motion-is-not-counted` and
  not `a-flashing-patch-takes-the-pixels-that-moved-with-it`

#### Scenario: A flash with weak parts

- **WHEN** 16 of every 32 columns flash and the others get brighter with them by less than any
  critical difference
- **THEN** every result but that of the Trace Center 2024 proposal lists
  `a-flashing-patch-takes-the-pixels-that-moved-with-it`, and none lists
  `balanced-motion-is-not-counted`

#### Scenario: A flash on still content

- **WHEN** the whole frame flashes between dark and bright
- **THEN** no result lists either interpretation
