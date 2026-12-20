# ofcom-annex-1 Specification

## Purpose
The limits of Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017) that seizurecheck
checks a video against, and the display the rule set assumes. Today these are the limits for
luminance flashes and red flashes on SDR and HDR content.

## Requirements

### Requirement: A luminance transition is a change of 20 cd/m2 or more below 160 cd/m2

Under Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3, a change
in screen luminance SHALL count as a transition when the brighter state exceeds the darker one by
20 cd/m2 or more and the darker state is below 160 cd/m2. Luminance is compared in units of
1/65,536 cd/m2.

#### Scenario: A change of exactly 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, exactly
  20 cd/m2 apart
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

Under Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1, a
pixel SHALL belong to the flash area when it has more than three flashes, counted as more than
six transitions, within any one-second period.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

### Requirement: The flash area may cover no more than one quarter of the frame

Under Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1, the
rule set SHALL fail at a frame when the flash area is more than one quarter of the pixels of the
frame. An area of exactly one quarter passes.

#### Scenario: Exactly a quarter of a 1920 by 1080 frame

- **WHEN** 518,400 of the 2,073,600 pixels have seven transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 518,401 pixels have seven transitions within one second
- **THEN** the rule set fails, and the failure names Annex 1, paragraph 3.1.1

### Requirement: The nine-frame allowance applies when both directions are far enough apart

Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1 accepts
flashes whose leading edges are 9 frames or more apart. seizurecheck SHALL read this as 360 ms, 9
frames at 25 frames per second, and every verdict SHALL list it as `nine-frames-are-360-ms`. Its
lenient reading SHALL be evaluated: a pixel whose runs in both directions are each at least 9 frames
of the video apart is acceptable. A pixel SHALL fail on its count alone. Refer to ADR 0157 and
ADR 0449.

#### Scenario: Nine frames at 25 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 25 frames per second, 360 ms
- **THEN** the rule set passes

#### Scenario: Eight frames at 25 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 25 frames per second, 320 ms
- **THEN** the rule set fails

#### Scenario: Nine frames at 30 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 30 frames per second, 300 ms
- **THEN** the rule set fails, its verdict lists `nine-frames-are-360-ms`, each failure rests on
  it alone, read leniently as 9 frames of the video (ADR 0165), and the video would pass under the
  lenient readings

#### Scenario: Eight frames at 30 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 30 frames per second
- **THEN** the rule set fails, and the failures remain under the lenient readings

#### Scenario: Nine frames apart in one direction

- **WHEN** seven runs fall within one second at 30 frames per second, the rises 9 frames apart and
  the falls closer
- **THEN** the rule set fails, no failure rests on one reading alone, and the video would pass under
  the lenient readings, because it takes both the 9 frames of the video and the allowance in either
  direction to accept it

### Requirement: SDR video is measured with the curve of Ofcom's voltage table

For SDR video, the rule set SHALL use the photometric model fitted to the voltage table of the
annex, with white at 200 cd/m2. This is an interpretation, recorded in ADR 0042.

#### Scenario: 8-bit code value 90

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 16 and code value
  90, which is 20.47 cd/m2 above black
- **THEN** each change is a transition
- **AND** with code value 89, 19.91 cd/m2 above black, none is

### Requirement: A red transition needs a chromaticity distance of more than 0.2

Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3 calls a
transition to or from a saturated red potentially harmful and gives no number for it. The rule
set SHALL use the definition of ISO 9241-391: exactly one of the two colours is a saturated red
and they are more than 0.2 apart on the CIE 1976 u'v' diagram, compared exactly (ADR 0210).
This is an interpretation, recorded in ADR 0016, and a result lists it as
`red-flash-by-the-iso-definition`.

#### Scenario: The nearest distance above 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (197, 96, 37), a saturated red, and
  (194, 66, 217), which are 0.20000023 apart and differ by 0.01 cd/m2
- **THEN** each change is a red transition

#### Scenario: The nearest distance below 0.2

- **WHEN** a frame of 8-bit sRGB content flashes between (210, 96, 56), a saturated red, and
  (197, 73, 230), which are 0.19999620 apart
- **THEN** no change is a red transition

#### Scenario: A distance just over 0.2 that rounding would put under it

- **WHEN** a frame of 8-bit BT.709 video in narrow range flashes on the display of Ofcom's
  voltage table between (129, 16, 16), a saturated red, and (111, 63, 92), which are 0.2000189
  apart and would be 0.1999999 apart with u' and v' rounded to 1/65,536
- **THEN** each change is a red transition

### Requirement: More than three red flashes within any one second break the limit

Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3 names a
transition to or from a saturated red next to the luminance flash and gives it no limits of its
own. A pixel SHALL belong to the red flash area when it has more than three red flashes, counted
as more than six red transitions, within any one second, the count of paragraph 3.1.1. Red
transitions are counted apart from luminance transitions. This is an interpretation, recorded in
ADR 0048.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names Annex 1, paragraph 3

#### Scenario: The seventh red transition exactly one second after the first

- **WHEN** the whole frame has a red transition every five frames at 30 frames per second
- **THEN** the rule set passes
- **AND** with the seventh 29 frames after the first, it fails

### Requirement: The red flash area may cover no more than one quarter of the frame

The rule set SHALL fail at a frame when the red flash area is more than one quarter of the
pixels of the frame, the area limit of paragraph 3.1.1 for luminance flashes. An area of exactly
one quarter passes.

#### Scenario: Exactly one quarter of an eight by eight frame

- **WHEN** 16 of the 64 pixels have seven red transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 17 pixels have seven red transitions within one second
- **THEN** the rule set fails

### Requirement: Red in SDR video is measured with the curve of Ofcom's voltage table

For SDR video, the red share and the chromaticity SHALL come from the light of the photometric
model that the rule set uses for luminance, where video black gives some light.

#### Scenario: A dark red one code value below a saturated red

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between (25, 16, 16), which has a red
  share of 0.7917 with this curve, and (16, 30, 30)
- **THEN** no change is a red transition

#### Scenario: One code value more

- **WHEN** the frame flashes between (26, 16, 16), which has a red share of 0.8142, and
  (16, 30, 30), which is 0.2100 away
- **THEN** each change is a red transition

#### Scenario: A dark red against video black

- **WHEN** the frame flashes between (26, 16, 16) and (16, 16, 16), which gives light with this
  curve and is 0.1543 away
- **THEN** no change is a red transition
- **AND** with (40, 16, 16), which is 0.2241 from video black, each change is one

### Requirement: The rule set states its edition, and its analysis version starts at 1 and follows ADR 0032

The rule set SHALL name its standard as "Ofcom Guidance Notes, Section 2, Annex 1" and its edition
as the issue of 18 July 2017. Its analysis version SHALL go up with every change that could alter a
verdict against this standard, as ADR 0032 and ADR 0329 record, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number. Version 1 is the first
release's, as ADR 0329 records.

#### Scenario: The current analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names Ofcom Guidance Notes, Section 2, Annex 1, the issue of 18 July 2017,
  the analysis version that `crates/seizurecheck-core/tests/rule_set.rs` pins

### Requirement: HDR content gets the HDR limits of ITU-R BT.1702-3

The annex has no rule for HDR content. For PQ and HLG content the rule set SHALL count a change
of 20 cd/m2 or more with the darker state below 160 cd/m2 as a transition, the limit of paragraph 3.
With the darker state at 160 cd/m2 or more, a change SHALL be a transition when its Michelson
contrast is more than 1/17, the limit of ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1. This is
an interpretation recorded in ADR 0333.

#### Scenario: PQ, 20 cd/m2 above black

- **WHEN** 10-bit PQ content flashes between black and grey 377, 20.07 cd/m2
- **THEN** each change is a transition, and with grey 376, 19.80 cd/m2, none is

#### Scenario: HLG, 20 cd/m2 above a darker state below 160 cd/m2

- **WHEN** 10-bit HLG content flashes between grey 616, 100.29 cd/m2, and grey 644, 120.36 cd/m2
- **THEN** each change is a transition, and with grey 643, 119.57 cd/m2, none is

#### Scenario: PQ, a contrast on both sides of 1/17 at 1,000 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 723, 1,004.19 cd/m2, and grey 735,
  1,138.60 cd/m2, a Michelson contrast of 0.0627
- **THEN** each change is a transition, and with grey 734, 1,126.75 cd/m2, a contrast of 0.0575,
  none is

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit narrow-range PQ content in BT.2020 primaries flashes between (398, 495, 768),
  exactly 160 cd/m2, and (516, 576, 545), exactly 180 cd/m2
- **THEN** no change is a transition

#### Scenario: A bright PQ flash

- **WHEN** 10-bit PQ content changes over the whole frame between grey 571, 199.30 cd/m2, and
  grey 723, 1,004.19 cd/m2, every two frames at 25 frames per second for two seconds
- **THEN** the video fails for luminance flashes

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `hdr-limits-from-itu-r` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`

### Requirement: A regular pattern over the area limit of paragraph 5.1 fails

Under the Ofcom Guidance Notes, Section 2, Annex 1, paragraphs 5 and 5.1, a regular pattern
SHALL fail when it has more than five light-dark pairs of stripes and has been on screen for
0.5 s or longer. A stationary pattern SHALL fail over 40% of the frame and a changing one over
25%, and the pixels of changing tiles count toward the 40% too. The pattern-analysis capability says which stripes count.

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

- **WHEN** upright 10-bit PQ stripes with a period of 20 pixels alternate between grey 723,
  1,004.19 cd/m2, and grey 735, a Michelson contrast of 0.0627, over the whole frame of 1920 by
  1080, still for 16 frames at 30 frames per second
- **THEN** the video fails, and with grey 734, a contrast of 0.0575, it passes

#### Scenario: SDR video on Ofcom's table

- **WHEN** 8-bit SDR video stripes alternate between code values 16 and 89, 19.91 cd/m2 apart on
  Ofcom's table, or 16 and 90, 20.47 cd/m2 apart
- **THEN** the first passes and the second fails

### Requirement: Content that states a display gamma of 2.2 is measured with the curve of Ofcom's voltage table

Footnote 1 of the annex assumes a gamma of 2.2 for its voltage table. For content that states a
display gamma of 2.2, the rule set SHALL use the photometric model fitted to that voltage table,
with white at 200 cd/m2, as it does for SDR video, and SHALL list the interpretation
`gamma-2-2-content-on-the-ofcom-table`. This is an interpretation, recorded in ADR 0332.

#### Scenario: 8-bit code value 86

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 86, which is 20.39 cd/m2 above black, on every frame
  at 10 frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails

#### Scenario: 8-bit code value 85

- **WHEN** the same frames change between code value 0 and code value 85, which is 19.91 cd/m2 above black
- **THEN** no change is a transition and the rule set passes

### Requirement: Content that states a display gamma of 2.8 is measured with the curve of Ofcom's voltage table

Footnote 1 of the annex assumes a gamma of 2.2 for its voltage table, and its table is the display
of this rule set for every SDR signal. For content that states a display gamma of 2.8, the rule set
SHALL use the photometric model fitted to that voltage table, with white at 200 cd/m2, as it does
for SDR video, SHALL measure the frames once, and SHALL list the interpretation
`gamma-2-8-content-on-the-ofcom-table`. This is an interpretation, recorded in ADR 0433.

#### Scenario: 8-bit code value 86

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.8
  changes between code value 0 and code value 86, which is 20.39 cd/m2 above black, on every
  frame at 10 frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails
- **AND** the entry names no other display and no failure names its display

#### Scenario: 8-bit code value 85

- **WHEN** the same frames change between code value 0 and code value 85
- **THEN** no change is a transition and the rule set passes

### Requirement: A PNG that states a gamma is measured with its power and on the sRGB curve

For a PNG that states a gamma, the rule set SHALL use a power of 1 / gamma, with white at 200 cd/m2
and black at 0, SHALL list the interpretation `png-gamma-content-on-a-power-of-its-gamma`, SHALL
measure the frames again on the sRGB curve, and, where FFmpeg's tag names a display gamma for the
value, with the curve of Ofcom's voltage table once, and SHALL fail when any measurement fails. This
is an interpretation, recorded in ADR 0441.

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

### Requirement: Ofcom's allowance is read leniently in either direction

Every verdict under the rule set SHALL list `ofcom-pacing-follows-from-the-count`, and its lenient
reading SHALL be evaluated: a pixel whose runs in either direction are each at least 360 ms apart
on the frames' times within the counting window is acceptable. This is an interpretation, recorded
in ADR 0449.

#### Scenario: Rises 9 frames apart with close falls

- **WHEN** the whole frame changes at frames 2, 10, 11, 12, 20, 21, 29 and 30 at 25 frames per
  second, so the rises are 9 frames, 360 ms, apart and two falls 2 frames apart
- **THEN** the rule set fails, each failure rests on `ofcom-pacing-follows-from-the-count` alone,
  and the video would pass under the lenient readings

#### Scenario: One direction 360 ms apart at each frame rate

- **WHEN** the rises, or the falls, of seven transitions within one second are the fewest whole
  frames apart that last 360 ms or more, at 24, 24,000/1,001, 25, 30,000/1,001, 30, 50,
  60,000/1,001, 60 or 120 frames per second
- **THEN** the rule set fails, and each failure rests on `ofcom-pacing-follows-from-the-count`
  alone
- **AND** with one frame less no failure rests on it

#### Scenario: One direction 360 ms and 359 ms apart

- **WHEN** the rises of seven transitions within one second are 360 frames apart at 1,000 frames
  per second
- **THEN** each failure rests on `ofcom-pacing-follows-from-the-count` alone
- **AND** at 359 frames none does

### Requirement: Ofcom's leading edges do not reach the time by rounding

In a time base of a millisecond or finer, two runs that are 360 ms or more apart by less than a
tick SHALL count as closer when every two frames of the counting window as many frames apart last
as long or one tick less, and some last one tick less. Otherwise the times SHALL be taken as they
are. Refer to ADR 0449.

#### Scenario: 24 frames per second in whole milliseconds

- **WHEN** the rises of seven transitions within one second are 9 frames apart at 24,000/1,001 frames
  per second, in a file whose times are rounded to milliseconds
- **THEN** each failure rests on `ofcom-pacing-follows-from-the-count` alone
- **AND** at 8 frames none does

#### Scenario: Two pairs that reach 360 ms by rounding

- **WHEN** the rises of seven transitions within one second are 18 frames apart at 50.05 frames
  per second, and the times rounded to milliseconds put them 360 ms apart
- **THEN** no failure rests on `ofcom-pacing-follows-from-the-count` alone
