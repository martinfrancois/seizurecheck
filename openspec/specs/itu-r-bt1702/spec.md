# itu-r-bt1702 Specification

## Purpose
The limits of ITU-R BT.1702-3 (11/2023) that seizurecheck checks a video against, and the display the
rule set assumes. Today these are the limits for luminance flashes and red flashes on SDR and HDR
content.

## Requirements

### Requirement: A luminance transition is a change of 20 cd/m2 or more below 160 cd/m2

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, a change in screen luminance SHALL count
as a transition on SDR content when the brighter state exceeds the darker one by 20 cd/m2 or more
and the darker state is below 160 cd/m2. Luminance is compared in units of 1/65,536 cd/m2.

#### Scenario: A change of exactly 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, which are 929
  and 1,311,649 units, exactly 20 cd/m2 apart
- **THEN** each change is a transition

#### Scenario: A change one unit below 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 14 and grey 22,886, which are
  1,310,719 units apart
- **THEN** no change is a transition

#### Scenario: A darker state one unit below 160 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between (59,557, 59,353, 59,353), one unit
  below 160 cd/m2, and white
- **THEN** each change is a transition

#### Scenario: A darker state of exactly 160 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between (60,084, 59,209, 59,209), exactly
  160 cd/m2, and white
- **THEN** no change is a transition

### Requirement: More than three flashes within any one second break the limit

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, a pixel SHALL belong to the flash area
when it has more than three flashes, counted as more than six transitions, within any one second.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

### Requirement: The flash area may cover no more than 25% of the frame

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, the rule set SHALL fail at a frame when
the flash area is more than 25% of the pixels of the frame. An area of exactly 25% passes.

#### Scenario: Exactly 25% of a 1920 by 1080 frame

- **WHEN** 518,400 of the 2,073,600 pixels have seven transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 518,401 pixels have seven transitions within one second
- **THEN** the rule set fails, and the failure names Annex 1, Guideline 1

### Requirement: The pacing allowances apply when both directions are far enough apart

ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1 accepts flashes whose leading edges are 360 ms
or more apart at 50 Hz and 334 ms or more at 60 Hz. seizurecheck SHALL have no separate test for
this, so a pixel SHALL fail on its count alone: when the rises and the falls are both that far
apart, seven transitions never fall within one second; when only one direction is, they can, and
the count still applies. This is an interpretation, recorded in ADR 0157 and ADR 0449.

#### Scenario: Leading edges 360 ms apart at 50 frames per second

- **WHEN** six flashes have leading edges 18 frames apart at 50 frames per second, 360 ms
- **THEN** the rule set passes
- **AND** it still passes at 17 frames, 340 ms, and fails at 16 frames, 320 ms

#### Scenario: Leading edges 334 ms apart at 60 frames per second

- **WHEN** six flashes have leading edges 21 frames apart at 60 frames per second, 350 ms, the
  first whole number of frames at or above 334 ms
- **THEN** the rule set passes
- **AND** it still passes at 20 frames, 333.3 ms, and fails at 19 frames, 316.7 ms

#### Scenario: Leading edges 334 ms and 333 ms apart

- **WHEN** six flashes have leading edges 334 frames apart at 1,000 frames per second, 334 ms
- **THEN** the rule set passes
- **AND** at 333 frames, 333 ms, it fails, because seven transitions then span 999 ms

### Requirement: SDR video is measured on a BT.1886 display

For SDR video, the rule set SHALL use the BT.1886 photometric model with white at 200 cd/m2, as
ITU-R BT.1702-3 (11/2023), Annex 2, Table 1 does. This is an interpretation, recorded in ADR 0042.

#### Scenario: 10-bit code value 400

- **WHEN** a frame of 10-bit narrow-range SDR video flashes between code value 64 and code value
  400, which is 20.06 cd/m2
- **THEN** each change is a transition
- **AND** with code value 399, 19.91 cd/m2, none is

### Requirement: A red transition needs a chromaticity distance of more than 0.2

ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1 calls a transition to or from a saturated red
potentially harmful and gives no number for it. The rule set SHALL use the definition of ISO
9241-391: exactly one of the two colours is a saturated red and they are more than 0.2 apart on
the CIE 1976 u'v' diagram, compared exactly (ADR 0210). This is an interpretation, recorded in
ADR 0016, and a result lists it as `red-flash-by-the-iso-definition`.

#### Scenario: The nearest distance above 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (197, 96, 37), a saturated red, and
  (194, 66, 217), which are 0.20000023 apart and differ by 0.01 cd/m2
- **THEN** each change is a red transition

#### Scenario: The nearest distance below 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (210, 96, 56), a saturated red, and
  (197, 73, 230), which are 0.19999620 apart
- **THEN** no change is a red transition

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** a frame of 8-bit BT.709 video in narrow range flashes on a BT.1886 display between
  (210, 25, 29), a saturated red, and (173, 105, 144), which are 0.2000166 apart and would be
  0.1999990 apart with u' and v' rounded to 1/65,536
- **THEN** each change is a red transition

### Requirement: More than three red flashes within any one second break the limit

ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1 names a transition to or from a saturated red
next to the luminance flash and gives it no limits of its own. A pixel SHALL belong to the red
flash area when it has more than three red flashes, counted as more than six red transitions,
within any one second. Red transitions are counted apart from luminance transitions. This is an
interpretation, recorded in ADR 0048.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names Annex 1, Guideline 1

#### Scenario: The seventh red transition exactly one second after the first

- **WHEN** the whole frame has a red transition every five frames at 30 frames per second
- **THEN** the rule set passes
- **AND** with the seventh 29 frames after the first, it fails

### Requirement: The red flash area may cover no more than 25% of the frame

The rule set SHALL fail at a frame when the red flash area is more than 25% of the pixels of
the frame, the area limit of Annex 1, Guideline 1 for luminance flashes. An area of exactly 25%
passes.

#### Scenario: Exactly 25% of an eight by eight frame

- **WHEN** 16 of the 64 pixels have seven red transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 17 pixels have seven red transitions within one second
- **THEN** the rule set fails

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

### Requirement: Bright states of HDR content need a Michelson contrast of more than 1/17

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1, a change in PQ or HLG content SHALL count
as a transition when the darker state is below 160 cd/m2 and the brighter state exceeds it by
20 cd/m2 or more, or when the darker state is 160 cd/m2 or more and the Michelson contrast of the
two states is more than 1/17: `17 * (hi - lo) > hi + lo` in units of 1/65,536 cd/m2. A contrast
of exactly 1/17 SHALL be no transition. The boundary is recorded in ADR 0052.

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit narrow-range PQ content in BT.2020 primaries flashes between (398, 495, 768),
  exactly 160 cd/m2, and (516, 576, 545), exactly 180 cd/m2
- **THEN** no change is a transition

#### Scenario: PQ, one unit below 160 cd/m2

- **WHEN** 10-bit PQ content flashes between (451, 578, 348), one unit below 160 cd/m2, and (570,
  550, 624), exactly 20 cd/m2 brighter
- **THEN** each change is a transition

#### Scenario: PQ, a contrast above 1/17 at 1,000 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 723, 1,004.19 cd/m2, and grey 735, a contrast of
  0.0627
- **THEN** each change is a transition, and with grey 734, a contrast of 0.0575, none is

#### Scenario: HLG, the darker state on both sides of 160 cd/m2

- **WHEN** 10-bit HLG content flashes between grey 706, 183.06 cd/m2, and grey 686, 159.57 cd/m2,
  or grey 687, 160.66 cd/m2
- **THEN** each change is a transition with either darker state: 23.49 cd/m2 below 160 cd/m2 and
  a contrast of 0.0652 above it

#### Scenario: HLG, a contrast of exactly 1/17 above 160 cd/m2

- **WHEN** 10-bit HLG content flashes between (648, 697, 710), 160.001 cd/m2, and (712, 706,
  617), exactly 9/8 of it
- **THEN** no change is a transition

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`

#### Scenario: The reading of the boundary on every verdict

- **WHEN** any video is analysed against this rule set
- **THEN** the verdict lists `guideline-1-decides-the-bright-image-boundary` with ADR 0052

### Requirement: Regular patterns over the area limit break the limit

Under ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 2, with the numbers of Attachment 1 to
Annex 1, a regular pattern SHALL fail when it has six or more light-dark pairs of stripes and has
been on screen for 0.5 s or longer. A stationary pattern SHALL fail over 40% of the frame and a
changing one over 25%, and the pixels of changing tiles count toward the 40% too. The pattern-analysis capability says which stripes count.

#### Scenario: Exactly 40% and just over

- **WHEN** still upright stripes with a period of 20 pixels cover 1,024 by 810 pixels of a 1920
  by 1080 frame, exactly 40%, or 1,025 by 810, 40.04%
- **THEN** the first passes and the second fails

#### Scenario: A pattern that reverses its contrast

- **WHEN** stripes that reverse their contrast every 8 frames cover 648 by 800 pixels, exactly
  25%, or 649 by 800, 25.04%
- **THEN** the first passes and the second fails

#### Scenario: Half a second

- **WHEN** stripes over 50.4% of a frame at 30 frames per second are shown for 14 frames, then
  black
- **THEN** the video passes, and shown for 15 frames it fails

#### Scenario: Bright HDR stripes need a contrast of more than 1/17

- **WHEN** 10-bit PQ stripes alternate between grey 723, 1,004.19 cd/m2, and grey 735, a
  Michelson contrast of 0.0627, over the whole frame
- **THEN** the video fails, and between grey 723 and grey 734, a contrast of 0.0575, it passes

#### Scenario: SDR video on a BT.1886 display

- **WHEN** 8-bit SDR video stripes alternate between code values 16 and 99, 19.49 cd/m2 apart on
  a BT.1886 display, or 16 and 100, 20.06 cd/m2 apart
- **THEN** the first passes and the second fails

### Requirement: The rule set states its edition, and its analysis version starts at 1 and follows ADR 0032

The rule set SHALL name its standard as "ITU-R BT.1702-3" and its edition as "11/2023". Its analysis
version SHALL go up with every change that could alter a verdict against this standard, as ADR 0032
and ADR 0329 record, and `crates/seizurecheck-core/tests/rule_set.rs` pins the current number.
Version 1 is the first release's, as ADR 0329 records.

#### Scenario: The current analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names ITU-R BT.1702-3, edition 11/2023, the analysis version that
  `crates/seizurecheck-core/tests/rule_set.rs` pins

### Requirement: Content that states a display gamma of 2.2 is measured with a 2.2 power

ITU-R BT.1702-3 (11/2023), Annex 2, Table 1 names the BT.1886 display for SDR television. For
content that states a display gamma of 2.2, the rule set SHALL use the 2.2 power photometric model
with white at 200 cd/m2 and black at 0, and SHALL list the interpretation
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

ITU-R BT.1702-3 (11/2023), Annex 2, Table 1 names the BT.1886 display for SDR television. For
content that states a display gamma of 2.8, the rule set SHALL use the 2.8 power photometric model
with white at 200 cd/m2 and black at 0, and SHALL list the interpretation
`gamma-2-8-content-on-a-gamma-2-8-display`. The text does not name such content. This is an
interpretation, recorded in ADR 0433.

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

### Requirement: The leading-edge allowance is read leniently in either direction

Every verdict under the rule set SHALL list `pacing-follows-from-the-count`, and its lenient
reading SHALL be evaluated: a pixel whose runs in either direction are each at least 334 ms apart
on the frames' times within the counting window is acceptable. This is an interpretation, recorded
in ADR 0449.

#### Scenario: Rises 360 ms apart with close falls

- **WHEN** the whole frame rises at frames 2, 11, 20 and 29 at 25 frames per second, falls one
  frame before each later rise and falls again at frame 34
- **THEN** the rule set fails, each failure rests on `pacing-follows-from-the-count` alone, and
  the video would pass under the lenient readings
- **AND** the same holds at 30 frames per second with the rises 11 frames apart and at 50 frames
  per second with the rises 18 frames apart

#### Scenario: One direction 334 ms apart at each frame rate

- **WHEN** the rises, or the falls, of seven transitions within one second are the fewest whole
  frames apart that last 334 ms or more, at 24, 24,000/1,001, 25, 30,000/1,001, 30, 50,
  60,000/1,001, 60 or 120 frames per second
- **THEN** the rule set fails, and each failure rests on `pacing-follows-from-the-count` alone
- **AND** with one frame less no failure rests on it

#### Scenario: One direction 334 ms and 333 ms apart

- **WHEN** the rises of seven transitions within one second are 334 frames apart at 1,000 frames
  per second
- **THEN** each failure rests on `pacing-follows-from-the-count` alone
- **AND** at 333 frames none does

#### Scenario: Variable frame times

- **WHEN** frames come 17, 33 and 50 ms apart in turn, with an extra frame at each change, and the
  rises of seven transitions within one second are 334 ms apart
- **THEN** each failure rests on `pacing-follows-from-the-count` alone
- **AND** with the rises 333 ms apart none does

### Requirement: ITU-R's leading edges do not reach the time by rounding

In a time base of a millisecond or finer, two runs that are 334 ms or more apart by less than a
tick SHALL count as closer when every two frames of the counting window as many frames apart last
as long or one tick less, and some last one tick less. Otherwise the times SHALL be taken as they
are. Refer to ADR 0449.

#### Scenario: Rises 8 frames apart at 24 frames per second in whole milliseconds

- **WHEN** the rises of seven transitions within one second are 8 frames apart at 24 or
  24,000/1,001 frames per second, in a file whose times are rounded to milliseconds, so that some 8
  frames last 334 ms and others 333 ms
- **THEN** no failure rests on `pacing-follows-from-the-count`
- **AND** with the rises 9 frames apart each does

#### Scenario: A frame is missing

- **WHEN** the rises of that file are 8 frames, 334 ms in its times, apart, and a frame is missing
  right after them
- **THEN** each failure rests on `pacing-follows-from-the-count` alone
