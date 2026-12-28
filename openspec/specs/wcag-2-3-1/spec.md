# wcag-2-3-1 Specification

## Purpose
The limits of WCAG Success Criterion 2.3.1, "Three Flashes or Below Threshold", that seizurecheck checks
a video against. The criterion reads the same in WCAG 2.0, 2.1 and 2.2, so one rule set covers the
three. Today these are the limits for luminance flashes and red flashes on SDR and HDR content.

## Requirements

### Requirement: One rule set covers WCAG 2.0, 2.1 and 2.2

The rule set SHALL name its standard as "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1" and its
edition as "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula". Its analysis
version SHALL go up with every change that could alter a verdict against this criterion, as ADR 0032
and ADR 0329 record, and `crates/seizurecheck-core/tests/rule_set.rs` pins the current number. The
single choice is recorded in ADR 0010.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against WCAG 2.3.1
- **THEN** the result names WCAG 2.0, 2.1 and 2.2, the analysis version that
  `crates/seizurecheck-core/tests/rule_set.rs` pins

#### Scenario: The edition names the red flash definition

- **WHEN** `seizurecheck --help` lists the rule sets, or a report names the WCAG rule set
- **THEN** its edition reads "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red
  formula"

### Requirement: A luminance transition is a change of 10% of white or more below 80% of white

Under WCAG 2.2, in the definition of general flash and red flash thresholds, a change in relative
luminance SHALL count as a transition when the brighter state exceeds the darker one by 10% or
more of the maximum relative luminance and the darker state is below 0.80. seizurecheck measures SDR
content on a screen with white at 200 cd/m2, so the limits are 20 cd/m2 and 160 cd/m2, compared
in units of 1/65,536 cd/m2.

#### Scenario: A change of exactly 10% of white

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, exactly
  20 cd/m2 apart
- **THEN** each change is a transition

#### Scenario: A change one unit below 10% of white

- **WHEN** a frame of 16-bit sRGB content flashes between grey 14 and grey 22,886, which are
  1,310,719 units apart
- **THEN** no change is a transition

#### Scenario: A darker state one unit below 0.80

- **WHEN** a frame of 16-bit sRGB content flashes between (59,557, 59,353, 59,353), one unit
  below 160 cd/m2, and white
- **THEN** each change is a transition

#### Scenario: A darker state of exactly 0.80

- **WHEN** a frame of 16-bit sRGB content flashes between (60,084, 59,209, 59,209), exactly
  160 cd/m2, and white
- **THEN** no change is a transition

### Requirement: More than three flashes within any one second break the limit

Under WCAG 2.2, in the definition of general flash and red flash thresholds, a pixel SHALL belong
to the flash area when it has more than three flashes, counted as more than six transitions,
within any one second. The text has no upper limit on the flash rate, so every transition counts.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

#### Scenario: Alternating frames at 240 frames per second

- **WHEN** the whole frame alternates between black and white at 240 frames per second
- **THEN** the rule set fails and ISO 9241-391 fails at onset
- **AND** the Trace Center 2024 proposal merges the flashes and passes

### Requirement: The flash area may cover no more than 25% of any window of 341 by 256 CSS pixels

Under WCAG 2.2, definition of general flash and red flash thresholds with its note 1, the rule
set SHALL fail at a frame when the flash area that a window holds is more than 25% of the 10
degree field of view the window stands for, at any position. Exactly 25% passes. Under the
default viewing condition the field is 341 by 256 CSS pixels, scaled to the frame. The failure SHALL name the clause
"general flash and red flash thresholds".

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 21,824 pixels inside one window of 341 by 256 pixels have seven transitions within one
  second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 21,825 pixels inside one window change together in seven transitions within one second
- **THEN** the rule set fails

#### Scenario: The same area spread over two windows

- **WHEN** two blocks of 21,824 pixels each, 800 columns apart, have seven transitions within one
  second
- **THEN** the rule set passes, because no window holds more than 21,824 of them

#### Scenario: An area that passes on the whole frame

- **WHEN** 43,264 pixels in one block of a 1920 by 1080 frame change together in seven transitions within one
  second, 2.1% of the frame
- **THEN** the rule set fails, and ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass

### Requirement: Fine, balanced patterns do not count

WCAG 2.2 excepts fine, balanced patterns with squares smaller than 0.1 degree. seizurecheck SHALL drop
a transition under this rule set when no square of 0.1 degree around its pixel changes in one
direction at that frame, and the rising and falling transitions in a box of 0.2 degree around it
differ by a quarter of their number or less. A verdict SHALL list this interpretation only when a
transition was dropped. This is an interpretation, recorded in ADR 0055.

#### Scenario: Checkerboards with squares of 1, 2 and 3 pixels

- **WHEN** a checkerboard with squares of 1, 2 or 3 pixels over a 1920 by 1080 frame, where
  0.1 degree is 3.41 pixels under the default viewing condition, swaps its black and white
  squares seven times within one second
- **THEN** the rule set passes
- **AND** ITU-R BT.1702-3 fails

#### Scenario: Checkerboards with squares of 4 and 5 pixels

- **WHEN** the squares are 4 or 5 pixels a side
- **THEN** the rule set fails

#### Scenario: The interpretation is listed when it decided something

- **WHEN** a checkerboard with squares of 2 pixels is analysed
- **THEN** the verdict lists the interpretation
- **AND** with squares of 4 pixels it does not

#### Scenario: White noise

- **WHEN** every pixel of a 1920 by 1080 frame is black or white at random, new in every frame,
  for 40 frames
- **THEN** the rule set passes
- **AND** ITU-R BT.1702-3 fails

#### Scenario: A uniform block inside a fine pattern

- **WHEN** a block of 341 by 65 pixels changes as one inside a checkerboard with squares of 2
  pixels
- **THEN** the rule set fails

#### Scenario: Bars that alternate in direction

- **WHEN** vertical bars over a 1920 by 1080 frame swap black and white seven times within one
  second
- **THEN** the rule set passes for bars of 1 and 3 pixels and fails for bars of 2 and 4 pixels

### Requirement: SDR video is measured on a BT.1886 display

For SDR video, the rule set SHALL use the photometric model of a BT.1886 display with white at
200 cd/m2, because WCAG's guidance sends content outside sRGB to the limits of ITU-R BT.1702. This
is an interpretation, recorded in ADR 0042.

#### Scenario: 8-bit code value 100

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 16 and code value
  100, which is 20.06 cd/m2 on a BT.1886 display
- **THEN** each change is a transition
- **AND** with code value 99, 19.49 cd/m2, none is

### Requirement: A red transition needs a chromaticity distance of more than 0.2

Under WCAG 2.2, note 3 of the definition of general flash and red flash thresholds, a change
SHALL count as a red transition when exactly one of the two colours is a saturated red, with a
red share of 0.8 or more, and the two are more than 0.2 apart on the CIE 1976 u'v' diagram. The
rule set uses this definition for WCAG 2.0 and 2.1 too, as ADR 0010 records. The distance is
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
- **THEN** they are not far enough apart, because the text asks for more than the limit

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** a frame of 8-bit BT.709 video in narrow range flashes on a BT.1886 display between
  (210, 25, 29), a saturated red, and (173, 105, 144), which are 0.2000166 apart and would be
  0.1999990 apart with u' and v' rounded to 1/65,536
- **THEN** each change is a red transition

### Requirement: More than three red flashes within any one second break the limit

Under WCAG 2.2, in the definition of general flash and red flash thresholds, a pixel SHALL belong
to the red flash area when it has more than three red flashes, counted as more than six red
transitions, within any one second. Red transitions are counted apart from luminance
transitions. This is an interpretation, recorded in ADR 0048.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names the clause "general
  flash and red flash thresholds"

#### Scenario: Alternating frames at 144 frames per second

- **WHEN** the whole frame alternates between grey 127 and the red primary at 144 frames per
  second
- **THEN** the rule set fails and ISO 9241-391 fails at onset
- **AND** the Trace Center 2024 proposal merges the red flashes and passes

### Requirement: The red flash area may cover no more than 25% of any window of 341 by 256 CSS pixels

The rule set SHALL fail at a frame when the red flash area that a window holds is more than 25%
of the field of the window that its luminance flash area is measured in, at any position. Exactly 25% passes. The exception for
fine, balanced patterns SHALL apply to red transitions as it does to luminance transitions,
because the text excepts such patterns from both thresholds.

#### Scenario: Exactly 25% of the window on a 1920 by 1080 frame

- **WHEN** 21,824 pixels inside one window of 341 by 256 pixels have seven red transitions
  within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 21,825 pixels inside one window change together in seven red transitions within one second
- **THEN** the rule set fails with a red flash failure that names the window

#### Scenario: A fine checkerboard of grey and red

- **WHEN** a checkerboard of grey 127 and the red primary with squares of 2 pixels over a 1920
  by 1080 frame swaps its colours seven times within one second
- **THEN** the rule set passes, and ITU-R BT.1702-3 fails
- **AND** with squares of 4 pixels the rule set fails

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

### Requirement: HDR content gets the limits of the Understanding page

For PQ and HLG content the rule set SHALL use the limits the Understanding page for 2.3.1 takes
from ITU-R BT.1702: a change of 20 cd/m2 or more with the darker state below 160 cd/m2 is a
transition, and with the darker state at 160 cd/m2 or more a Michelson contrast of 1/17 or
greater, as the page words it: `17 * (hi - lo) >= hi + lo` in units of 1/65,536 cd/m2. This is an
interpretation, recorded in ADR 0042.

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit narrow-range PQ content in BT.2020 primaries flashes between (398, 495, 768),
  exactly 160 cd/m2, and (516, 576, 545), exactly 180 cd/m2
- **THEN** each change is a transition, where ITU-R BT.1702-3 counts none

#### Scenario: PQ, a contrast below 1/17 between bright states

- **WHEN** 10-bit PQ content flashes between grey 633, 388.83 cd/m2, and grey 643, 432.47 cd/m2,
  43.64 cd/m2 apart at a contrast of 0.0531
- **THEN** no change is a transition

#### Scenario: HLG, a contrast on both sides of 1/17 near the peak

- **WHEN** 10-bit HLG content flashes between grey 920, 861.28 cd/m2, and grey 936, a contrast of
  0.0596
- **THEN** each change is a transition, and with grey 935, a contrast of 0.0559, none is

#### Scenario: HLG, a contrast of exactly 1/17 above 160 cd/m2

- **WHEN** 10-bit HLG content flashes between (648, 697, 710), 160.001 cd/m2, and (712, 706,
  617), exactly 9/8 of it
- **THEN** each change is a transition

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `hdr-limits-of-the-understanding-page` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`

### Requirement: The text has no pattern rule

The text of WCAG 2.3.1 has no rule on regular patterns. The rule set SHALL have no pattern rule, its
result SHALL hold no pattern result, and a report SHALL say that its verdict says nothing about
patterns.

#### Scenario: Stripes over the whole frame

- **WHEN** still upright stripes with a period of 20 pixels cover the whole frame
- **THEN** the result of WCAG 2.3.1 holds no pattern result, and its verdict depends on flashes only

### Requirement: Luminance changes follow adjacent peaks and valleys

Under WCAG 2.2, definition of general flash and red flash thresholds, Note 2, luminance changes MUST have no duration cutoff. Equal samples MUST preserve the turning point. A reversal MUST reach the critical difference before changing the tracked direction. Smaller reversals MUST preserve the larger excursion. This filtering is an interpretation recorded in ADR 0235. Existing counting and area rules apply; red detection retains its duration interpretation.

#### Scenario: Slow triangle above the luminance threshold

- **WHEN** the whole frame repeats sRGB greys 0, 56, 79, 96, 110, 96, 79, 56 at 30 frames per second
- **THEN** WCAG fails on luminance flashing even though no two steps reach the critical difference

#### Scenario: Fades below the flash frequency limit

- **WHEN** whole-frame fades alternate between black and white with half-second holds and no more than three flashes in any second
- **THEN** WCAG passes

#### Scenario: Repeated samples

- **WHEN** every frame of the slow triangle is repeated twice at twice the frame rate
- **THEN** the WCAG verdict is unchanged

### Requirement: A WCAG time range retains its preceding turning points

A WCAG analysis limited to a time range MUST analyse frames from the beginning of the input and report only findings inside the requested range. This preserves turning points whose age has no finite upper bound.

#### Scenario: A rise begins before the usual context margin

- **WHEN** a rise begins before the finite flash-counting context and reaches its critical difference inside a requested range
- **THEN** the range uses the same turning point as whole-file analysis

#### Scenario: A small dip inside a larger rise

- **WHEN** the whole frame repeats sRGB greys 149, 162, 160, 172 at 60 frames per second
- **THEN** WCAG fails because the dip does not erase the larger rising excursion

### Requirement: Results disclose the retained red trajectory restrictions

Under ADRs 0252, 0280, 0291 and 0500, every WCAG result MUST explain the borrowed 66 ms limit on
sampled red comparisons, the separate synchronized single-channel reading and the separate
reading between turning points of the red share with its two counts. It MUST disclose the
requirement for exactly one saturated-red endpoint, direction by entering or leaving red, and
that a colour passed on the way to a turning point of the share is not compared.

#### Scenario: A passing video

- **WHEN** WCAG analysis passes a video
- **THEN** the existing red interpretation explains all retained trajectory restrictions and
  the comparison it leaves out

#### Scenario: A red flash failure

- **WHEN** WCAG analysis fails a video for red flashing
- **THEN** the same disclosure accompanies the failure without claiming an alternative verdict

#### Scenario: Another standard is selected

- **WHEN** analysis selects a rule set other than WCAG
- **THEN** this WCAG-specific disclosure is absent and its existing interpretation remains

### Requirement: Synchronized coarse areas undergoing single-channel red excursions

Under ADR 0280, WCAG 2.2 SC 2.3.1 MUST also count monotone excursions on one linear-light
RGB axis. The endpoints MUST have defined chromaticity, opposite red classes and UCS distance
above 0.2. A hold preserves the leg.

#### Scenario: An oscillation missed by short comparisons

- **WHEN** the full field repeatedly moves from sRGB (255,0,0) to (255,0,255) and back in 16-frame
  monotone legs at 120 fps, with each short comparison below the distance limit
- **THEN** WCAG reports red flashing

#### Scenario: Adjacent blue codes at the distance limit

- **WHEN** such a triangle rises linearly in blue code to 216 or 217 at fixed red 255 and green 0
- **THEN** the former passes and the latter fails for red flashing

### Requirement: The WCAG single-channel count measures a common area

The supplemental count MUST require coarse support and the same pixels with shared origins and crossing dates.
A completed measurement MUST survive unrelated events until its first leg leaves the counting second. Both counts and areas MUST remain independent of
the sampled reading.

#### Scenario: Concurrent area in opposite phases

- **WHEN** two coarse 144-pixel patches in a viewing field of 872 pixels undergo seven synchronous
  qualifying excursions within a second in either relative phase
- **THEN** their 288 pixels qualify together

#### Scenario: Separate bursts

- **WHEN** those patches undergo successive slow bursts and each stops before the other begins
- **THEN** their areas do not combine in the supplemental count

### Requirement: Bound the concurrent area of successive bursts

For the sampled count, check the whole counting second and the lookback of its admitted sampled transitions of the
measured kind. If all RGB changes anywhere in the picture fit in two successive rectangles
each within the field area limit, the count SHALL be zero. An admitted luminance change from
an extreme other than the preceding sample SHALL retain the per-pixel luminance reading for
its counting second. See ADR 0282.

#### Scenario: Separate small bursts

- **WHEN** adjacent 12 by 12 patches in a field of 34.1 by 25.6 pixels change seven times each
  at 120 fps, first one patch and then the other, with an immediate handoff or 56 still pictures between them
- **THEN** the patches pass the area check

#### Scenario: Concurrent patches change in opposite directions

- **WHEN** the same two coarse patches make seven qualifying changes together in opposite directions
- **THEN** their 288 pixels exceed a quarter of the 872-pixel field and the analyzer reports a failure

#### Scenario: Exactly a quarter

- **WHEN** all the RGB changes in each interval occupy a rectangle of exactly one quarter of the field
- **THEN** the area bound applies

#### Scenario: A pixel over a quarter

- **WHEN** a coarse rectangle one pixel over a quarter makes seven qualifying changes in one second
- **THEN** the pixels exceed the area limit and the analyzer reports a failure

#### Scenario: The first step of a gradual rise leaves the counting second

- **WHEN** two patches share the first step of their initial rise, complete their rises
  separately and each accumulate seven runs whose count still needs the shared step
- **THEN** expiry of that first picture from the counting second preserves the overlapping area

### Requirement: Red transitions run between turning points of the red share

WCAG 2.2 SC 2.3.1 MUST also count red transitions between turning points of each pixel's red
share R/(R + G + B) in linear light, with no limit of time. A change counts when the two colours
lie on opposite sides of the saturated-red test and more than 0.2 apart in the CIE 1976 UCS
diagram. A reversal that is no red transition starts the sequence again in one count and changes
nothing in a second one. This interprets Notes 2 and 3 of the threshold definition (ADRs 0291,
0500).

#### Scenario: A gradual flash that changes two components at once

- **WHEN** the full field moves at 120 fps from sRGB (255,0,0) to (255,60,225), 0.2074 away, and
  back in legs of 16 frames, with green rising early and blue late and every comparison within
  66 ms below 0.2
- **THEN** WCAG, ITU-R, Ofcom and ISO fail for red flashing alone, NHK/JBA fails for red
  flashing too, and the Trace Center 2024 proposal passes

#### Scenario: Adjacent blue codes at the distance limit on the curved path

- **WHEN** that flash ends at (255,60,218), 0.1999 from the red, or at (255,60,219), 0.2010
  from it
- **THEN** the former passes and the latter fails for red flashing

#### Scenario: Seven legs inside a second at every frame rate

- **WHEN** the same flash has legs of 3 frames at 23.976, 24 and 25 fps, of 4 at 29.97 and 30,
  of 7 at 50, of 8 at 59.94 and 60, or of 17 at 120
- **THEN** WCAG fails for red flashing
- **AND** with legs one frame longer, WCAG passes

#### Scenario: Seven legs at variable frame times

- **WHEN** seven legs of eight frames, 14 ms apart, end 1100 ms into a video whose last frame
  of held red is at 101 ms
- **THEN** WCAG fails for red flashing
- **AND** with that frame at 100 ms or at 99 ms, WCAG passes

#### Scenario: One fade and six changes

- **WHEN** the full field makes one such leg, or six, and then holds its colour
- **THEN** WCAG passes
- **AND** with seven legs, WCAG fails for red flashing

#### Scenario: Legs of a second each

- **WHEN** the full field makes eight such legs of 120 frames each at 120 fps
- **THEN** WCAG passes

#### Scenario: A small reversal inside a leg

- **WHEN** each leg of the flash steps back by one of its sixteen samples once and goes on
- **THEN** WCAG fails for red flashing, because a reversal of the share makes a turning point
  only when it is a red transition

#### Scenario: Legs along two components from the same red

- **WHEN** four legs along blue and three along green leave and reach the same red within one
  second
- **THEN** WCAG fails for red flashing

#### Scenario: A colour between red and cyan that is held longer than 66 ms

- **WHEN** a video at 30 fps repeats (25,134,134), a cyan, the red primary and two frames of
  (204,78,78), which is 0.1115 from the red primary and no saturated red
- **THEN** WCAG fails for red flashing, because the red is a peak of the share and the cyan the
  next valley
- **AND** ITU-R, Ofcom, ISO and NHK/JBA fail for it too, and the Trace Center 2024 proposal passes

#### Scenario: A frame without light

- **WHEN** a pixel shows a frame without light
- **THEN** it has no red share there and the reading starts over at its next colour
- **AND** a red against black counts under the sampled comparison alone

#### Scenario: A far red that is not the peak of the share

- **WHEN** the full field moves at 120 fps from sRGB (59,52,0) to (128,0,64), 0.2028 away, on to
  (96,32,0), 0.1418 from the first colour and of a higher red share, and back the same way,
  3.75 times a second with every comparison within 66 ms below 0.2
- **THEN** WCAG passes, a limit that the page of what a pass does not cover lists

#### Scenario: A curved flash after a red of higher share

- **WHEN** the full field shows one frame of blue and 20 of (96,30,0) at 120 fps and then moves
  between (96,0,31) and (96,94,51), 0.2187 apart, in curved legs of 16 frames, where
  (96,94,51) is 0.1628 from (96,30,0)
- **THEN** the first leg is no red transition, the second is one, measured from the colour
  farthest back since the extreme of the share, and each later leg is one, measured from the
  extreme
- **AND** WCAG fails for red flashing with eight legs and passes with seven

#### Scenario: A cycle whose share turns four times

- **WHEN** the full field cycles at 120 fps in legs of 8 frames from sRGB (255,0,90) to
  (255,0,248), 0.1876 away, to (255,93,0), of a lower red share than the first colour and
  0.2060 from the second, to (143,143,0), 0.1650 away, and back to the first colour, 0.2287
  from the fourth, or through the same colours the other way round
- **THEN** WCAG fails for red flashing, because the unbroken reading keeps the first colour as
  the peak through the smaller reversals

#### Scenario: Thirteen legs of that cycle inside a second

- **WHEN** the same cycle has legs of 1 frame at 23.976, 24 and 25 fps, of 2 at 29.97 and 30,
  of 3 at 50, of 4 at 59.94 and 60, or of 9 at 120
- **THEN** WCAG fails for red flashing
- **AND** with legs one frame longer, WCAG passes

### Requirement: The count between turning points measures a common area

The count between turning points MUST require coarse support and the same pixels with shared
origins and crossing dates, as the single-channel count does. The sampled count, the
single-channel count and this count MUST remain independent, and each frame MUST report the
largest of them (ADR 0291).

#### Scenario: A flash along one component after a red of higher share

- **WHEN** the full field shows one frame of blue and 20 of (96,30,0) at 120 fps and then moves
  along green between (96,0,33) and (96,98,33), 0.2244 apart, in seven legs of 16 frames, where
  (96,98,33) is 0.1665 from (96,30,0)
- **THEN** the single-channel count reaches seven and WCAG fails for red flashing
- **AND** with legs of 18 frames, WCAG passes

### Requirement: Content that states a display gamma of 2.2 is measured with a 2.2 power

WCAG's guidance sends content outside sRGB to the limits of ITU-R BT.1702. For content that states a
display gamma of 2.2, the rule set SHALL use the 2.2 power photometric model with white at 200 cd/m2
and black at 0, and SHALL list the interpretation `gamma-2-2-content-on-a-gamma-2-2-display`. The
text does not name such content. This is an interpretation, recorded in ADR 0332.

#### Scenario: 8-bit code value 90

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 90, which is 20.23 cd/m2, on every frame
  at 10 frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails

#### Scenario: 8-bit code value 89

- **WHEN** the same frames change between code value 0 and code value 89, which is 19.74 cd/m2
- **THEN** no change is a transition and the rule set passes

### Requirement: Content that states a display gamma of 2.8 is measured with a 2.8 power

WCAG's guidance sends content outside sRGB to the limits of ITU-R BT.1702. For content that states a
display gamma of 2.8, the rule set SHALL use the 2.8 power photometric model with white at 200 cd/m2
and black at 0, and SHALL list the interpretation `gamma-2-8-content-on-a-gamma-2-8-display`. The
text does not name such content. This is an interpretation, recorded in ADR 0433.

#### Scenario: Greys 235 and 255

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.8
  changes between code value 235, which is 159.11 cd/m2, and code value 255 on every frame at 10
  frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails, and each failure names the display
  with a gamma of 2.8

#### Scenario: Greys 236 and 255

- **WHEN** the same frames change between code value 236, which is 161.02 cd/m2, and 255
- **THEN** no change is a transition on either display and the rule set passes

### Requirement: Content that states a display gamma is also measured on a television

For content that states a display gamma of 2.2 or 2.8, the rule set SHALL measure the frames on the
display the content states and again on the BT.1886 display, with white at 200 cd/m2 and black at 0,
and SHALL fail when either measurement fails. It SHALL list the interpretation
`stated-display-gamma-also-on-a-television`. This is an interpretation, recorded in ADR 0433.

#### Scenario: Greys 232 and 255 with a stated gamma of 2.2

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 232 and code value 255 on every frame at 10 frames a second for
  3 seconds
- **THEN** the grey 232 is 162.45 cd/m2 at the 2.2 power and 159.41 cd/m2 on the BT.1886
  display, so each change is a transition on the television alone
- **AND** the rule set fails, and each failure names the BT.1886 display

#### Scenario: Greys 233 and 255 with a stated gamma of 2.2

- **WHEN** the same frames change between code value 233 and 255
- **THEN** no change is a transition on either display and the rule set passes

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
