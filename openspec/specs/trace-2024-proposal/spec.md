# trace-2024-proposal Specification

## Purpose
The limits of the Trace Center 2024 proposal that seizurecheck checks a video against. It is a proposal
by the Trace Center, read in its text of 17 December 2024, and not a standard. Today these are the
limits for luminance flashes and red flashes on SDR and HDR content.

## Requirements

### Requirement: The rule set is labelled as a proposal

The rule set SHALL name itself "Trace Center 2024 proposal" and SHALL say in its edition that it is
the proposal of 17 December 2024 and not a standard. Its analysis version SHALL go up with every
change that could alter a verdict against the proposal, as ADR 0032 and ADR 0329 record, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against the Trace Center 2024 proposal
- **THEN** the result names the proposal, the analysis version that
  `crates/seizurecheck-core/tests/rule_set.rs` pins, and says that it is not a standard

### Requirement: A luminance transition is a change of 10% of the reference luminance, or a contrast of 1/17 for bright states

Under the Trace Center 2024 proposal, definition of the critical transition difference for
luminance, a change SHALL count as a transition when the darker state is below 80% of the
reference luminance and the brighter state exceeds it by 10% of it or more. With the darker state
at 80% or above, it SHALL count when the Michelson contrast of the two states is 1/17 or more, on
SDR content too. The reference luminance of SDR content is 200 cd/m2.

#### Scenario: A change of exactly 10% of the reference luminance

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, exactly
  20 cd/m2 apart
- **THEN** each change is a transition

#### Scenario: A change one unit below 10% of the reference luminance

- **WHEN** a frame of 16-bit sRGB content flashes between grey 14 and grey 22,886, which are
  1,310,719 units apart
- **THEN** no change is a transition

#### Scenario: A contrast of exactly 1/17

- **WHEN** a frame of 16-bit sRGB content flashes between (60,084, 59,209, 59,209), exactly
  160 cd/m2, and (63,952, 62,184, 62,184), exactly 180 cd/m2
- **THEN** each change is a transition under this rule set, and under none of WCAG, ITU-R,
  Ofcom and ISO

#### Scenario: A contrast one unit below 1/17

- **WHEN** the brighter state is (63,927, 62,191, 62,191), one unit below 180 cd/m2
- **THEN** no change is a transition

#### Scenario: A darker state below 80% with a high contrast

- **WHEN** a frame of 8-bit sRGB content flashes between grey 100 and grey 120, 12.08 cd/m2 apart
  at a Michelson contrast of 0.19
- **THEN** no change is a transition, because below 80% the difference decides

### Requirement: More than six transitions within any one second break the limit

Under the main provision of the Trace Center 2024 proposal, the rule set SHALL fail at a frame
when any pixel has more than six counted transitions, which are three flashes, within any one
second.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails, and the failure names the clause "main provision, luminance
  transitions"

### Requirement: A transition counts when 25% or more of a window changes in step with it

Under the Trace Center 2024 proposal, definitions of the potentially hazardous area threshold
and of sufficiently synchronized transitions, a transition of a pixel SHALL count only when the
pixels with a transition in its direction within 20 ms of it, in a window holding the pixel, are
25% or more of that window's 10 degree field. By default the field is 416 by 416 CSS pixels,
scaled to the frame. This is an interpretation, recorded in ADR 0046, ADR 0049 and ADR 0444.

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 43,264 pixels inside one window of 416 by 416 pixels have seven transitions within one
  second, all in step
- **THEN** the rule set fails

#### Scenario: One pixel less

- **WHEN** 43,263 pixels have them
- **THEN** the rule set passes

#### Scenario: Two areas in step

- **WHEN** two areas of 21,632 pixels each, inside one window, change in the same frames seven
  times within one second
- **THEN** the rule set fails

#### Scenario: Two areas 33.3 ms apart

- **WHEN** the second area changes one frame after the first at 30 frames per second, or two
  frames after it at 60 frames per second
- **THEN** the rule set passes, and WCAG 2.3.1 fails

#### Scenario: Two areas exactly 20 ms apart

- **WHEN** the second area changes one frame after the first at 50 frames per second
- **THEN** the rule set fails
- **AND** at 49 frames per second, 20.4 ms apart, it passes

#### Scenario: Opposite directions in the same frame

- **WHEN** one area rises in the frames in which the other falls
- **THEN** the two do not add up and the rule set passes

#### Scenario: A small area in step with two large areas in turn

- **WHEN** two areas of 45,760 pixels each change four times within one second at frames of
  their own, and an area of 100 pixels between them changes in each of those eight frames in the
  direction of the large area that changes with it
- **THEN** the rule set fails with a flash area of 100 pixels
- **AND** every other rule set passes
- **AND** the small area alone passes, and the two large areas alone pass

### Requirement: Transitions in the same direction within 15 ms merge

Under the Trace Center 2024 proposal, definition of fast flashes, a run that starts 15 ms or less
after the newest run of the same direction SHALL add no run and move that run to its own time. A
verdict SHALL list this interpretation only when a run merged. This is an interpretation,
recorded in ADR 0047.

#### Scenario: Exactly 15 ms

- **WHEN** the whole frame alternates between black and white at 400/3 frames per second, so that
  transitions in the same direction are exactly 15 ms apart
- **THEN** the rule set passes

#### Scenario: Just over 15 ms

- **WHEN** the whole frame alternates at 133 frames per second, 15.04 ms apart
- **THEN** the rule set fails

#### Scenario: 144 and 240 frames per second

- **WHEN** the whole frame alternates between black and white at 144 or at 240 frames per second
- **THEN** the rule set passes and lists the interpretation
- **AND** at 120 frames per second it fails

### Requirement: SDR video is measured on a BT.1886 display

For SDR video, the rule set SHALL use the photometric model of a BT.1886 display with white at
200 cd/m2 and black at 0, which the proposal names for SDR television. Reading SDR video as SDR
television is an interpretation, recorded in ADR 0452: a verdict on SDR video SHALL list
`sdr-video-is-television-on-a-bt1886-display`, which has no lenient reading.

#### Scenario: 8-bit code value 100

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 16 and code value
  100, which is 20.06 cd/m2 on a BT.1886 display
- **THEN** each change is a transition
- **AND** with code value 99, 19.49 cd/m2, none is

#### Scenario: A darker state above 160 cd/m2

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 216, 160.86 cd/m2,
  and white
- **THEN** each change is a transition under this rule set by its contrast rule, and under none
  of WCAG, ITU-R, Ofcom and ISO

#### Scenario: The same signal tagged as television and as sRGB

- **WHEN** the whole frame changes every 3 frames at 25 frames per second for 3 seconds between
  black and a signal at 0.361 of the range, 17.31 cd/m2 on the BT.1886 display and 21.40 cd/m2 on
  the sRGB curve
- **THEN** tagged BT.709, the rule set passes the file and lists
  `sdr-video-is-television-on-a-bt1886-display`
- **AND** tagged sRGB, the rule set fails the file and does not list it

### Requirement: A red transition needs a chromaticity distance of 0.2 or more

Under the Trace Center 2024 proposal, definition of the critical transition difference for red,
a change SHALL count as a red transition when exactly one of the two colours is a saturated red,
with a red share of 0.8 or more, and the two are 0.2 or more apart on the CIE 1976 u'v' diagram.
The limit itself counts, which is this text's own boundary, as ADR 0017 records. The distance is
compared on the exact fractions u' and v' are, as ADR 0210 records.

#### Scenario: The nearest distance above 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (197, 96, 37), a saturated red, and
  (194, 66, 217), which are 0.20000023 apart and differ by 0.01 cd/m2
- **THEN** each change is a red transition

#### Scenario: The nearest distance below 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (210, 96, 56), a saturated red, and
  (197, 73, 230), which are 0.19999620 apart
- **THEN** no change is a red transition

#### Scenario: A distance of exactly the limit

- **WHEN** the distance of the rule set is set to 1/4 and two colours are exactly 16,384 units of
  1/65,536 apart
- **THEN** they are far enough apart, because the limit itself counts

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** a frame of 8-bit BT.709 video in narrow range flashes on a BT.1886 display between
  (210, 25, 29), a saturated red, and (173, 105, 144), which are 0.2000166 apart and would be
  0.1999990 apart with u' and v' rounded to 1/65,536
- **THEN** each change is a red transition

### Requirement: More than six red transitions within any one second break the limit

Under the main provision of the Trace Center 2024 proposal, the rule set SHALL fail at a frame
when any pixel has more than six counted red transitions within any one second. Red transitions
are counted apart from luminance transitions. This is an interpretation, recorded in ADR 0048.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names the clause "main
  provision, red transitions"

### Requirement: A red transition counts when 25% or more of a window changes in step with it

A red transition of a pixel SHALL be counted only when the pixels with a red transition in the
same direction within 20 ms of it, in a window of the rule set that holds the pixel, are 25% or
more of the window's field. Red
transitions in the same direction within 15 ms SHALL merge like luminance transitions. Red
transitions and luminance transitions SHALL not add up to one area.

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 43,264 pixels inside one window of 416 by 416 pixels have seven red transitions
  within one second, all in step
- **THEN** the rule set fails with a red flash failure that names no window

#### Scenario: One pixel less

- **WHEN** 43,263 pixels have them
- **THEN** the rule set passes

#### Scenario: Two red areas in step

- **WHEN** two areas of 21,632 pixels each, inside one window, change between grey 127 and the
  red primary in the same frames seven times within one second
- **THEN** the rule set fails
- **AND** with the second area one frame late at 30 frames per second, or two frames late at 60
  frames per second, 33.3 ms, it passes

#### Scenario: A luminance area and a red area in step

- **WHEN** one of the two areas changes between black and white and the other between grey 127
  and the red primary, in the same frames
- **THEN** the rule set passes

#### Scenario: Alternating frames at 144 frames per second

- **WHEN** the whole frame alternates between grey 127 and the red primary at 144 frames per
  second
- **THEN** the rule set passes, because the red transitions merge
- **AND** at 120 frames per second it fails

### Requirement: Red in SDR video is measured on the BT.1886 display

For SDR video, the red share and the chromaticity SHALL come from the light of the BT.1886
photometric model that the rule set uses for luminance, where video black gives no light.

#### Scenario: A dark red against a dark cyan

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between (25, 16, 16) and
  (16, 30, 30)
- **THEN** each change is a red transition: the first colour has a red share of 1 on this
  display and the two are 0.3195 apart

#### Scenario: A dark red against video black

- **WHEN** the frame flashes between (26, 16, 16) and (16, 16, 16)
- **THEN** each change is a red transition, because video black gives no light on this display

### Requirement: HDR content has a reference luminance of 200 cd/m2

Under the Trace Center 2024 proposal, definition of the reference luminance, PQ and HLG content
SHALL have a reference of 200 cd/m2 on the luminance of ITU-R BT.2100's transfer functions. The
critical difference SHALL be the same shares of it as for SDR content: 10% of the reference,
20 cd/m2, with the darker state below 80% of it, 160 cd/m2, and a Michelson contrast of 1/17 or
more above that. A verdict on such content SHALL list `pq-at-its-absolute-luminance` or
`hlg-on-a-1000-cd-m2-display`.

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit narrow-range PQ content in BT.2020 primaries flashes between (398, 495, 768),
  exactly 160 cd/m2, and (516, 576, 545), exactly 180 cd/m2
- **THEN** each change is a transition

#### Scenario: PQ, 20 cd/m2 above a darker state below 160 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 509, 99.91 cd/m2, and grey 526, 121.08 cd/m2
- **THEN** each change is a transition, and with grey 525, 119.73 cd/m2, none is

#### Scenario: PQ, a contrast on both sides of 1/17 at 1,000 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 723, 1,004.19 cd/m2, and grey 735, a contrast of
  0.0627
- **THEN** each change is a transition, and with grey 734, a contrast of 0.0575, none is

#### Scenario: PQ, the darker state on both sides of 160 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 563, 182.58 cd/m2, and grey 551, 159.97 cd/m2,
  or grey 552, 161.75 cd/m2
- **THEN** each change is a transition with either darker state: 22.61 cd/m2 below 160 cd/m2 and
  a contrast of 0.0605 above it

#### Scenario: HLG at 12 bit, 20 cd/m2 above black

- **WHEN** 12-bit HLG content flashes between black and grey 1446, 20.04 cd/m2
- **THEN** each change is a transition, and with grey 1445, 19.9957 cd/m2, none is

### Requirement: The text has no pattern rule

The text of the Trace Center 2024 proposal has no rule on regular patterns. The rule set SHALL have no pattern rule, its
result SHALL hold no pattern result, and a report SHALL say that its verdict says nothing about
patterns.

#### Scenario: Stripes over the whole frame

- **WHEN** still upright stripes with a period of 20 pixels cover the whole frame
- **THEN** the result of the Trace Center 2024 proposal holds no pattern result, and its verdict depends on flashes only

### Requirement: A Trace failure has a display focus at its first reported frame

A reported Trace failure SHALL carry a display focus: the scaled Trace window containing
the greatest number of pixels over the transition-count limit at its first reported frame.
Ties SHALL use row order and the window size SHALL be clipped to the frame. The focus SHALL
remain unchanged as the span grows and SHALL NOT affect verdicts or measurements.
ADR 0253 records this display choice, not a rule of the proposal.

#### Scenario: Two separated clusters

- **WHEN** a 192 by 108 frame has 441 failing pixels in columns 10 through 30 and rows 10 through 30, and 484 in columns 130 through 151 and rows 60 through 81
- **THEN** the default-viewing focus starts at column 110, row 40 and is 42 by 42 pixels, the
  window that holds the Trace field of 41.6 by 41.6 pixels
- **AND** the total area remains 925 pixels and the full bounds include both clusters

#### Scenario: Equal maxima

- **WHEN** several positions contain the same greatest number of failing pixels
- **THEN** the focus uses the topmost position and then the leftmost

#### Scenario: A window larger than the frame

- **WHEN** a Trace failure has a 42 by 42 window on a 20 by 108 frame
- **THEN** the focus width is 20 and its height is 42, without changing the region used by the rule

#### Scenario: A later cluster becomes larger

- **WHEN** a later frame in one failure span has a larger remote failing cluster
- **THEN** the first reported frame's focus remains and the existing peak area and union bounds still update

#### Scenario: A time range begins inside a failure

- **WHEN** an analysis reports a range starting after the whole video's failure began
- **THEN** its focus describes the first reported failing frame, not an unreported context frame

#### Scenario: Other rule sets

- **WHEN** a failure belongs to a rule set other than Trace
- **THEN** its display focus is absent and its existing window and bounds are unchanged

### Requirement: Content that states a display gamma of 2.2 is measured with a 2.2 power

The proposal names the BT.1886 display in its definition of the reference luminance. For content
that states a display gamma of 2.2, the rule set SHALL use the 2.2 power photometric model with
white at 200 cd/m2 and black at 0, and SHALL list the interpretation
`gamma-2-2-content-on-a-gamma-2-2-display`. The text does not name such content. This is an
interpretation, recorded in ADR 0332.

#### Scenario: 8-bit code value 90

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 90, which is 20.23 cd/m2, on every frame
  at 10 frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails

#### Scenario: 8-bit code value 89

- **WHEN** the same frames change between code value 0 and code value 89, which is 19.74 cd/m2
- **THEN** no change is a transition and the rule set passes

### Requirement: Content that states a display gamma of 2.8 is measured with a 2.8 power

The proposal names the BT.1886 display in its definition of the reference luminance. For content
that states a display gamma of 2.8, the rule set SHALL use the 2.8 power photometric model with
white at 200 cd/m2 and black at 0, and SHALL list the interpretation
`gamma-2-8-content-on-a-gamma-2-8-display`. The text does not name such content. This is an
interpretation, recorded in ADR 0433.

#### Scenario: Greys 235 and 255

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.8
  changes between code value 235, which is 159.11 cd/m2, and code value 255 on every frame at 10
  frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails, with failures that name the
  display with a gamma of 2.8

### Requirement: Content that states a display gamma is also measured on a television

For content that states a display gamma of 2.2 or 2.8, the rule set SHALL measure the frames on the
display the content states and again on the BT.1886 display, with white at 200 cd/m2 and black at 0,
and SHALL fail when either measurement fails. It SHALL list the interpretation
`stated-display-gamma-also-on-a-television`. This is an interpretation, recorded in ADR 0433.

#### Scenario: Greys 232 and 255 with a stated gamma of 2.2

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 232 and code value 255 on every frame at 10 frames a second for
  3 seconds
- **THEN** each change is a transition on both displays, and the rule set fails with failures
  that name the display with a gamma of 2.2 and failures that name the BT.1886 display

#### Scenario: A flash the stated display alone counts

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 94, which is 22.26 cd/m2 at the 2.2 power and
  18.23 cd/m2 on the BT.1886 display, on every frame at 10 frames a second for 3 seconds
- **THEN** the rule set fails, and each failure names the display with a gamma of 2.2

### Requirement: A PNG that states a gamma is measured with its power and on the sRGB curve

For a PNG that states a gamma, the rule set SHALL use a power of 1 / gamma, with white at 200 cd/m2
and black at 0, SHALL list the interpretation `png-gamma-content-on-a-power-of-its-gamma`, SHALL
measure the frames again on the sRGB curve, and, where FFmpeg's tag names a display gamma for the
value, with that gamma and on the BT.1886 display, and SHALL fail when any measurement fails. The
text does not name such content. This is an interpretation, recorded in ADR 0441.

#### Scenario: Greys 0 and 80 with a gamma of 0.55556

- **WHEN** the whole frame of an 8-bit PNG that states a gamma of 0.55556 changes between code
  value 0 and code value 80, which is 24.82 cd/m2 at a power of 1.8 and 16.04 cd/m2 on the sRGB
  curve, on every frame at 10 frames a second for 3 seconds
- **THEN** the rule set fails, and each failure names the display with a power of 1.8

#### Scenario: Greys 0 and 90 with a gamma of 0.33333

- **WHEN** the whole frame of an 8-bit PNG that states a gamma of 0.33333 changes between code
  value 0 and code value 90, which is 8.79 cd/m2 at a power of 3.0 and 20.45 cd/m2 on the sRGB
  curve, on every frame at 10 frames a second for 3 seconds
- **THEN** the rule set fails, each failure names the sRGB curve, and the rule set passes under
  the lenient reading
