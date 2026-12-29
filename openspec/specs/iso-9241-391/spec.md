# iso-9241-391 Specification

## Purpose
The limits of ISO 9241-391:2016 that seizurecheck checks a video against, restated from the
published text (ADR 0351): luminance flashes, red flashes and regular patterns. The text has no
HDR rule; for PQ and HLG content the rule set takes the HDR limits of ITU-R BT.1702-3 (ADR 0333).

## Requirements

### Requirement: A luminance transition is a change of 20 cd/m2 or more below 160 cd/m2

Under ISO 9241-391:2016, clause 5.2.1 a), a change in screen luminance SHALL count as
a transition when the brighter state exceeds the darker one by at least 20 cd/m2 and the darker
state is below 160 cd/m2. Luminance is compared in units of 1/65,536 cd/m2.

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

### Requirement: More than three flashes within one second break the limit

Under ISO 9241-391:2016, clause 5.2.1 c), a pixel SHALL belong to the flash area
when it has more than three flashes, counted as more than six transitions, within one second.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven transitions within one second

- **WHEN** the whole frame has seven transitions within one second
- **THEN** the rule set fails

### Requirement: Flashes at 65 per second or faster merge

For ISO 9241-391:2016 clauses 5.2.1 c) and 5.2.3 c), seizurecheck SHALL check two counts
independently at every presentation time. Count each pixel with seven through 129 runs in
the last second in one area. In the other, count pixels with at least seven runs after
merging runs of the same direction at most 1/65 s apart at the newer time. Either area
over one quarter of the frame SHALL fail. Keep areas separate. Use the larger area to measure
balanced transitions. Report merges as in ADR 0456.

#### Scenario: Exactly 65 flashes per second

- **WHEN** the whole frame alternates between black and white at 130 frames per second, so that
  transitions in the same direction are exactly 1/65 s apart
- **THEN** the merged count passes and the plain count fails during the onset

#### Scenario: Just under 65 flashes per second

- **WHEN** the whole frame alternates between black and white at 129 frames per second
- **THEN** the rule set fails

#### Scenario: A fast burst next to slower flashes

- **WHEN** the whole frame has six slow transitions and then a burst at 144 frames per second
  within the same second
- **THEN** the rule set fails, because the burst adds two transitions to the six

#### Scenario: A merged run stays among the newest runs

- **WHEN** the whole frame, at 240 frames per second, changes at the frames 1, 2, 4, 6, 60, 120,
  180, 242 and 243, so that the rise at frame 4 merges into the rise at frame 1 and the second
  before frame 243 holds the seven runs of the frames 4, 6, 60, 120, 180, 242 and 243
- **THEN** the rule set fails
- **AND** without the change at frame 243 the merged reading passes but the plain count fails earlier

#### Scenario: Short bursts

- **WHEN** two bursts each alternate the whole picture for ten transitions at 144 fps half a second apart
- **THEN** the plain count fails even when the merged count passes

#### Scenario: Just below the upper limit

- **WHEN** the whole picture alternates at 130 fps and 129 runs have started
- **THEN** the plain count fails

#### Scenario: At the upper limit

- **WHEN** the next change brings the count to 130 in the same rolling second
- **THEN** the plain count no longer fails at this frame and the earlier failure remains

#### Scenario: Two patches start a second apart

- **WHEN** two separate patches of 20% each alternate at 144 fps from frames 1 and 145 through 431
- **THEN** the largest plain area is 20% and the merged count passes

#### Scenario: A burst beside slower flashes

- **WHEN** two 20% patches each have eight merged runs but only one is below 130 plain runs
- **THEN** the merged area of 40% fails

#### Scenario: Each count qualifies a different patch

- **WHEN** the plain count qualifies only one 20% patch and the merged count only another
- **THEN** neither area exceeds one quarter and the rule set passes

#### Scenario: A fast burst on an object that moves

- **WHEN** a patch over 300 of 1,000 columns changes every frame at 144 frames per second for twelve
  frames and moves 60 columns a frame, so that no pixel changes more than six times
- **THEN** the rule set passes with a warning of a possible flash on a moving object, because the count
  of a flash that moves merges the changes
- **AND** the same patch fails where it stands still

### Requirement: The flash area may cover no more than one quarter of the frame

Under ISO 9241-391:2016, clause 5.2.1 b), the rule set SHALL fail at a frame when
the flash area is more than one quarter of the pixels of the frame. An area of exactly one
quarter passes.

#### Scenario: Exactly a quarter of a 1920 by 1080 frame

- **WHEN** 518,400 of the 2,073,600 pixels have seven transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 518,401 pixels have seven transitions within one second
- **THEN** the rule set fails, and the failure names clause 5.2.1

### Requirement: SDR video is measured with the curve of Ofcom's voltage table

For SDR video, the rule set SHALL use the photometric model fitted to Ofcom's voltage table, with
white at 200 cd/m2. Informative Annex F of ISO 9241-391:2016 gives the same table. This is an
interpretation, recorded in ADR 0042.

#### Scenario: 8-bit code value 90

- **WHEN** a frame of 8-bit narrow-range SDR video flashes between code value 16 and code value
  90, which is 20.47 cd/m2 above black
- **THEN** each change is a transition
- **AND** with code value 89, 19.91 cd/m2 above black, none is

### Requirement: A red transition needs a chromaticity distance of more than 0.2

Under ISO 9241-391:2016, 5.2.3 a), a change SHALL be a red transition when exactly one
of the two colours is a saturated red and they are more than 0.2 apart on the CIE 1976 u'v'
diagram. The number is the standard's own, so a result lists no interpretation for it. A distance
of exactly 0.2 would not be far enough. The distance is compared on the exact fractions u' and v'
are, as ADR 0210 records.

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

Under ISO 9241-391:2016, 5.2.3 c), a pixel SHALL belong to the red flash area when it
has more than three red flashes, counted as more than six red transitions, within any one
second. Red transitions are counted apart from luminance transitions.

#### Scenario: Six red transitions within one second

- **WHEN** the whole frame has six red transitions within one second
- **THEN** the rule set passes

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame has seven red transitions within one second
- **THEN** the rule set fails, and the failure is a red flash that names 5.2.3

#### Scenario: The seventh red transition exactly one second after the first

- **WHEN** the whole frame has a red transition every five frames at 30 frames per second
- **THEN** the rule set passes
- **AND** with the seventh 29 frames after the first, it fails

### Requirement: The red flash area may cover no more than one quarter of the frame

Under ISO 9241-391:2016, 5.2.3 b), the rule set SHALL fail at a frame when the red
flash area is more than one quarter of the pixels of the frame. An area of exactly one quarter
passes.

#### Scenario: Exactly one quarter of an eight by eight frame

- **WHEN** 16 of the 64 pixels have seven red transitions within one second
- **THEN** the rule set passes

#### Scenario: One pixel more

- **WHEN** 17 pixels have seven red transitions within one second
- **THEN** the rule set fails

### Requirement: Fast red flashes merge like fast luminance flashes

For ISO 9241-391:2016 clause 5.2.3 c), seizurecheck SHALL apply both counts to red flashes
independently of luminance flashes. For gradual red changes the upper bound uses crossing
dates. The seven qualifying changes still need their origins in the second, as in ADR 0456.

#### Scenario: Red and grey frames in turn at 144 frames per second

- **WHEN** the red primary and grey 127 alternate across the frame for a second and a half at 144 fps
- **THEN** the onset fails and the result lists the interpretation `fast-flashes-merge`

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

### Requirement: Regular patterns over the area limit break the limit

Under ISO 9241-391:2016, 5.3, a recommendation that seizurecheck counts as a failure, a stationary
pattern SHALL fail with nine or more light-dark pairs of stripes over more than 40% of the frame,
and a changing one with six or more over more than 25%. The pixels of changing tiles count toward
the 40% too, and the time on screen is the 0.5 s the text states. A failure SHALL say that the
clause is a recommendation. The pattern-analysis capability says which stripes count.

#### Scenario: Eight and nine pairs of still stripes

- **WHEN** a stationary pattern of 6 or 8 light stripes on black covers more than 40% of the frame
- **THEN** the video passes under ISO 9241-391 and fails under ITU-R BT.1702-3, and with 9 light
  stripes it fails under both

#### Scenario: Half a second without a short-pattern warning

- **WHEN** stripes over 50.4% of a frame at 30 frames per second are shown for 14 frames, then
  black
- **THEN** the video passes with no warning, because the text states the time on screen itself

### Requirement: Content that states a display gamma of 2.2 is measured with the curve of Ofcom's voltage table

The rule set measures SDR video with the curve fitted to the voltage table of Ofcom's Guidance
Notes, Section 2, Annex 1, which assumes a gamma of 2.2. For content that states a display gamma of
2.2, the rule set SHALL use the photometric model fitted to that voltage table, with white at 200
cd/m2, as it does for SDR video, and SHALL list the interpretation
`gamma-2-2-content-on-the-ofcom-table`. This is an interpretation, recorded in ADR 0332.

#### Scenario: 8-bit code value 86

- **WHEN** the whole frame of 8-bit full-range content that states a display gamma of 2.2
  changes between code value 0 and code value 86, which is 20.39 cd/m2 above black, on every frame
  at 10 frames a second for 3 seconds
- **THEN** each change is a transition and the rule set fails

#### Scenario: 8-bit code value 85

- **WHEN** the same frames change between code value 0 and code value 85, which is 19.91 cd/m2 above black
- **THEN** no change is a transition and the rule set passes

### Requirement: HDR content gets the HDR limits of ITU-R BT.1702-3

ISO 9241-391:2016 has no rule for HDR content. For PQ and HLG content the rule set SHALL count a
change of 20 cd/m2 or more with the darker state below 160 cd/m2 as a transition, the limit of 5.2.1
a). With the darker state at 160 cd/m2 or more, a change SHALL be a transition when its Michelson
contrast is more than 1/17, the limit of ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1. This is an
interpretation recorded in ADR 0333.

#### Scenario: HLG, 20 cd/m2 above black

- **WHEN** 10-bit HLG content flashes between black and grey 362, 20.12 cd/m2
- **THEN** each change is a transition, and with grey 361, 19.96 cd/m2, none is

#### Scenario: PQ at 12 bit, 20 cd/m2 above black

- **WHEN** 12-bit PQ content flashes between black and grey 1507, 20.0019 cd/m2
- **THEN** each change is a transition, and with grey 1506, 19.94 cd/m2, none is

#### Scenario: HLG, a contrast on both sides of 1/17 near the peak

- **WHEN** 10-bit HLG content flashes between grey 920, 861.28 cd/m2, and grey 936,
  970.54 cd/m2, a Michelson contrast of 0.0596
- **THEN** each change is a transition, and with grey 935, 963.31 cd/m2, a contrast of 0.0559,
  none is

#### Scenario: HLG, a contrast of exactly 1/17 above 160 cd/m2

- **WHEN** 10-bit HLG content flashes between (648, 697, 710), 160.001 cd/m2, and
  (712, 706, 617), exactly 9/8 of it
- **THEN** no change is a transition

#### Scenario: A bright HLG flash

- **WHEN** 10-bit HLG content changes over the whole frame between grey 720, 201.74 cd/m2, and
  grey 940, 1,000 cd/m2, every two frames at 25 frames per second for two seconds
- **THEN** the video fails for luminance flashes

#### Scenario: Bright HDR stripes need a contrast of more than 1/17

- **WHEN** upright 10-bit HLG stripes with a period of 20 pixels alternate between grey 920 and
  grey 936 over the whole frame of 1920 by 1080, still for 16 frames at 30 frames per second
- **THEN** the video fails, and with grey 935 it passes

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `hdr-limits-from-itu-r` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`

### Requirement: Verdicts against ISO 9241-391 follow the 2016 text, and its analysis version starts at 1

The rule set SHALL name its standard as "ISO 9241-391:2016" and its edition as "first edition of
1 February 2016", and cite the clause numbers of that text. Its analysis version SHALL go up with
every change that could alter a verdict against this standard, as ADR 0032 and ADR 0329 record, and
`crates/seizurecheck-core/tests/rule_set.rs` pins the current number. Version 1 is the first
release's, as ADR 0329 records. ADR 0351 records that the rule set follows the 2016 text.

#### Scenario: The name and the edition

- **WHEN** a video is analysed against ISO 9241-391
- **THEN** the summary names it "ISO 9241-391:2016" on its row, with the verdict
- **AND** both reports name "ISO 9241-391:2016" with the edition "first edition of 1 February
  2016"

#### Scenario: A pattern failure names the clause of the 2016 text

- **WHEN** a stationary pattern of 9 light stripes on black covers more than 40% of the frame for
  more than 0.5 s
- **THEN** the ISO 9241-391 failure names clause 5.3

### Requirement: Content that states a display gamma of 2.8 is measured with the curve of Ofcom's voltage table

The rule set measures SDR video with the curve fitted to the voltage table of Ofcom's Guidance
Notes, Section 2, Annex 1. For content that states a display gamma of 2.8, the rule set SHALL use
the photometric model fitted to that voltage table, with white at 200 cd/m2, as it does for SDR
video, SHALL measure the frames once, and SHALL list the interpretation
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
