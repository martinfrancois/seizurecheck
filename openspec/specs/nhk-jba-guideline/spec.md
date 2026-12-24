# nhk-jba-guideline Specification

## Purpose
The limits of the NHK/JBA guideline, in its revision of 1 April 2020, that seizurecheck checks a video
against, and the display the rule set assumes. Today these are the limits for luminance flashes,
red flashes and scene changes on SDR and HDR content.

## Requirements

### Requirement: On SDR content a luminance transition is a change of 20 cd/m2 or more

Rule 1 (2) of the NHK/JBA guideline, revision of 1 April 2020, judges flashing from a luminance
change of 10 percent or more. A change in screen luminance SHALL count as a transition on SDR
content when the brighter state exceeds the darker one by 20 cd/m2 or more, whatever the level of
the darker state. Luminance is compared in units of 1/65,536 cd/m2.

#### Scenario: A change of exactly 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 60 and grey 22,892, which are 929
  and 1,311,649 units, exactly 20 cd/m2 apart
- **THEN** each change is a transition

#### Scenario: A change one unit below 20 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 14 and grey 22,886, which are
  1,310,719 units apart
- **THEN** no change is a transition

#### Scenario: A darker state above 160 cd/m2

- **WHEN** a frame of 16-bit sRGB content flashes between grey 59,638, which is 161.48 cd/m2, and
  grey 62,791, exactly 20 cd/m2 above it
- **THEN** each change is a transition
- **AND** between grey 59,547 and grey 62,706, one unit less apart, none is

### Requirement: The percentages of the guideline are shares of a 200 cd/m2 peak

The guideline states its luminance changes for SDR content as 10 and 20 percent and does not say
of what. The rule set SHALL read them as 20 and 40 cd/m2: its reading for HDR content puts those
numbers in their place, and its note 1 sets the peak of an SDR signal to 200 cd/m2. This is an interpretation, recorded in ADR 0050, and a result that used the numbers for
SDR content, also on PQ and HLG content with no pixel above 200 cd/m2, lists it as
`percentages-are-shares-of-the-sdr-peak`.

#### Scenario: The limits in cd/m2

- **WHEN** a caller reads the limits of the rule set for SDR content
- **THEN** the critical difference is 20 cd/m2, and the strength limits of the relaxed tier and
  of scene changes are 40 cd/m2

### Requirement: More than three flashes within one second are held against the relaxed tier

Under rule 1, a pixel SHALL belong to the flash area when it has more than three flashes, counted
as more than six transitions, within one second. Rule 1 (2) names an area above one quarter of
the screen: while the flash area is more than 25% of the pixels of the frame, the relaxed tier of
rule 1 (3) SHALL decide. An area of exactly 25% is no finding.

#### Scenario: Six transitions within one second

- **WHEN** the whole frame has six transitions within one second
- **THEN** the rule set passes without a warning

#### Scenario: Seven gentle transitions within one second

- **WHEN** the whole frame changes seven times within one second between 8-bit sRGB grey 108 and
  grey 142, which are 24.11 cd/m2 apart
- **THEN** the rule set passes with a warning that names rule 1 (3)

#### Scenario: The seventh transition exactly one second after the first

- **WHEN** the seventh transition is 30 frames after the first at 30 frames per second
- **THEN** the rule set passes without a warning
- **AND** at 29 frames it passes with a warning

#### Scenario: Exactly a quarter of an eight by eight frame

- **WHEN** 16 of the 64 pixels have seven transitions within one second
- **THEN** the rule set passes without a warning
- **AND** with 17 pixels it passes with a warning

#### Scenario: Other frame rates

- **WHEN** seven transitions span 23 frames at 24 frames per second, 59 frames at 60, or 29
  frames at 30,000/1,001
- **THEN** the rule set passes with a warning
- **AND** with one frame more at each rate it passes without one

### Requirement: Vivid red inside the flash area refuses the relaxed tier

Under NHK/JBA rule 1 (3), revision of 1 April 2020, when the luminance flash area exceeds a
quarter of the frame, the rule set SHALL fail at the three-flash limit if any pixel in it has a
red transition in the same second. A sampled or gradual transition under either red test
suffices. This interpretation of rule 1 (1) and (3) in ADR 0407 preserves the duration of the
tier use. A red transition outside the area SHALL NOT refuse or reset the tier.

#### Scenario: Vivid red on a pixel inside the luminance flash area

- **WHEN** more than 25% of the frame has seven gentle luminance transitions within one second and
  at least one of those flashing pixels also has a vivid red transition within the same one-second
  window
- **THEN** the rule set fails with a luminance flash limit failure naming rule 1 (3)
- **AND** no relaxed-tier warning is issued for that use

#### Scenario: A vivid red pixel outside the luminance flash area

- **WHEN** half of the frame has gentle luminance transitions lasting longer than two seconds and
  a single pixel outside that half has an equal-luminance vivid red transition during the span
- **THEN** the rule set still fails for the duration of the relaxed tier without resetting the
  ongoing use

#### Scenario: A single gradual red transition inside the flash area

- **WHEN** the luminance flash area exceeds a quarter of the frame and a pixel in it has a
  gradual red transition in that second without a sampled red transition
- **THEN** the rule set reports a luminance flash limit failure under rule 1 (3)
- **AND** that single red transition does not cause a rule 1 (1) failure

#### Scenario: A red transition expires during a batch

- **WHEN** a red transition on a flashing pixel is still in the one-second window when the
  luminance flash area first exceeds a quarter of the frame, but leaves the window before
  the end of the batch
- **THEN** the first such frame has the same rule 1 (3) failure as when analysed frame by frame
- **AND** the expired transition does not refuse the tier on later frames

### Requirement: The relaxed tier allows at most five flashes within one second

Under rule 1 (3), the rule set SHALL fail at a frame when the flash area is over the area limit
and the pixels with more than five flashes, counted as more than ten transitions, within one
second are more than 25% of the pixels of the frame. The failure SHALL name rule 1 (3) and this
limit.

#### Scenario: Ten transitions within one second

- **WHEN** the whole frame has ten gentle transitions within one second
- **THEN** the rule set passes with a warning

#### Scenario: Eleven transitions within one second

- **WHEN** the whole frame has eleven gentle transitions within one second
- **THEN** the rule set fails for more than five flashes, with 11 transitions in the failure
- **AND** with the eleventh exactly one second after the first, it passes with a warning

#### Scenario: Fast flashes on exactly a quarter of the frame

- **WHEN** 16 of 64 pixels have eleven transitions within one second and one more pixel has seven
- **THEN** the rule set passes with a warning
- **AND** with 17 pixels at eleven transitions it fails

### Requirement: The relaxed tier allows a luminance change of 40 cd/m2 or less

Under rule 1 (3), the luminance change is kept to 20 percent or less. The rule set SHALL fail at
a frame when the flash area is over the area limit and those of its pixels that have a run
stronger than the strength limit within one second are more than 25% of the pixels of the frame.
On SDR content the strength limit is 40 cd/m2, and a change of exactly 40 cd/m2 stays within the
tier. The failure SHALL name rule 1 (3) and this limit.

#### Scenario: A change of exactly 40 cd/m2

- **WHEN** half of a frame of 16-bit sRGB content changes seven times within one second between
  grey 407 and grey 31,789, which are 2,621,440 units apart, exactly 40 cd/m2
- **THEN** the rule set passes with a warning

#### Scenario: A change one unit above 40 cd/m2

- **WHEN** the two greys are 522 and 31,799, which are 2,621,441 units apart
- **THEN** the rule set fails for the strength

#### Scenario: Strong flashes on exactly a quarter of the frame

- **WHEN** 16 of 64 pixels change seven times within one second between black and white and one
  more pixel changes as often between grey 108 and grey 142
- **THEN** the rule set passes with a warning
- **AND** with 17 pixels between black and white it fails

#### Scenario: A strong flash more than a second ago

- **WHEN** a flash between black and white is followed, more than one second later, by seven
  transitions between black and grey 90 within one second
- **THEN** the rule set passes with a warning
- **AND** when the seven runs within one second include the strong flash, it fails

### Requirement: The strength of a run is its largest change

The strength of a run SHALL be the largest change between the luminance before its first member
and any of its members. How the strength is measured is recorded in ADR 0086.

#### Scenario: A run in two steps

- **WHEN** half of a frame of 8-bit sRGB content repeats grey 0, grey 90, grey 125, grey 125,
  grey 90 and grey 0, which are 0, 20.45 and 41.02 cd/m2, at 30 frames per second
- **THEN** the rule set fails for the strength, because the two steps up are one run that ends
  41.02 cd/m2 above the black before it

#### Scenario: A fall after a slow rise

- **WHEN** half of an eight by eight frame of 8-bit sRGB content rises from black by 29.99 cd/m2
  in one frame and by 24.11 cd/m2 more over the next two frames, falls back to black in one
  frame, and repeats that every six frames at 30 frames per second
- **THEN** the rule set fails for the strength of the relaxed tier, because each fall is a run of
  54.10 cd/m2
- **AND** with a rise of 20.45 and 18.48 cd/m2 and a fall of 38.92 cd/m2 it passes with a warning

### Requirement: The relaxed tier allows no more than two seconds in a row

Under rule 1 (3), flashing above the criterion of rule 1 (2) never goes on for more than 2
seconds. The rule set SHALL fail from the frame at which the duration of the flashing is longer
than 2 seconds, and the failure SHALL name rule 1 (3), this limit, and the two transitions the
duration runs between. A duration of exactly 2 seconds stays within the tier.

#### Scenario: Exactly two seconds

- **WHEN** the whole frame has a gentle transition every third frame from frame 3 to frame 63 at
  30 frames per second
- **THEN** the rule set passes with a warning

#### Scenario: One frame more than two seconds

- **WHEN** the transitions go from frame 3 to frame 60 and one more comes at frame 64
- **THEN** the rule set fails from frame 64 to frame 74, and the failure names the transitions at
  frame 3 and frame 64

#### Scenario: Other frame rates

- **WHEN** such flashing lasts 48 frames at 24 frames per second, 120 frames at 60, or 59 frames
  at 30,000/1,001
- **THEN** the rule set passes with a warning
- **AND** with one frame more at each rate it fails for the duration

### Requirement: The duration runs between transitions of the flash area

The duration SHALL run from the oldest transition of the flash area within the second before the
first frame at which the flash area is over the area limit, to the latest transition of the
flash area while it stays over the limit. This is an interpretation, recorded in ADR 0050 and
ADR 0086.

#### Scenario: A pause

- **WHEN** two seconds of such flashing are followed by 36 frames without a transition and by two
  more seconds of flashing
- **THEN** the rule set passes with two warnings

### Requirement: A pixel with more transitions than the analysis keeps dates the flashing early

Where a pixel had more transitions in the first second of the flashing than the analysis keeps
for it, the duration SHALL run from the first frame of that second, and the result SHALL list
the interpretation `relaxed-duration-from-the-start-of-the-second`. This is an interpretation,
recorded in ADR 0086.

#### Scenario: More transitions than the analysis keeps

- **WHEN** at 60 frames per second a quarter of the frame changes at every frame from frame 1 on,
  and from frame 106 on one more pixel has more than three flashes within one second
- **THEN** the duration runs from frame 47, the first frame of the second before frame 106, and
  the result lists `relaxed-duration-from-the-start-of-the-second`
- **AND** the rule set passes with a warning when the fast changes end at frame 167, and fails
  when they end at frame 168

#### Scenario: Gentle flashing shorter than two seconds in a batch

- **WHEN** at 25 frames per second half of the frame has a gentle transition at every third frame
  over 48 frames, and the frames are analysed in batches
- **THEN** the rule set passes with a warning at every width, as when analysed frame by frame
- **AND** the result does not list `relaxed-duration-from-the-start-of-the-second`

### Requirement: A red transition follows the definition of ISO 9241-391

Rule 1 (1) asks for particular care with flashing of "vivid red" and gives no number. The rule
set SHALL use the definition of ISO 9241-391 for a red transition: exactly one of the two colours is
a saturated red and they are more than 0.2 apart on the CIE 1976 u'v' diagram. This is an
interpretation, recorded in ADR 0016, and a result lists it as `red-flash-by-the-iso-definition`.

#### Scenario: Seven red transitions within one second

- **WHEN** the whole frame changes seven times within one second between (197, 96, 37), a
  saturated red, and (194, 66, 217), which is just more than 0.2 away and as bright
- **THEN** the rule set fails with a red flash failure that names rule 1 (1) and the flash limit
- **AND** with six such changes, or with the seventh exactly one second after the first, it
  passes without a warning

### Requirement: Red flashes have no relaxed tier

The rule set SHALL fail at a frame when the pixels with more than three red flashes, counted as
more than six red transitions, within one second are more than 25% of the pixels of the frame,
whatever the strength and the duration of the flashing. This is an interpretation, recorded in
ADR 0016, and a result lists it as `red-has-no-relaxed-tier`.

#### Scenario: Red flashes that the tier would allow as luminance flashes

- **WHEN** half of the frame changes seven times within one second between grey 60 and the red
  primary, which are 33.48 cd/m2 apart
- **THEN** the rule set reports a red flash failure under rule 1 (1) and a luminance flash
  failure at the three-flash limit under rule 1 (3) for the same pixels (ADR 0407)
- **AND** the result has no relaxed-tier warning

#### Scenario: Exactly a quarter of the frame

- **WHEN** 16 of 64 pixels have seven red transitions within one second
- **THEN** the rule set passes
- **AND** with 17 pixels it fails

### Requirement: A scene change is a strong transition on at least 80% of the frame

Rule 2 limits inversions and abrupt scene changes whose luminance change exceeds 20 percent. A
frame SHALL be a scene change when at least 80% of its pixels have a transition stronger than the
strength limit at that frame, in either direction. On SDR content the strength limit is 40 cd/m2,
with no condition on the darker state. The guideline gives no share of the frame. The 80% is an
interpretation, recorded in ADR 0050, and a result lists it as
`scene-change-on-most-of-the-frame`.

#### Scenario: 80 percent of a ten by ten frame

- **WHEN** 80 of 100 pixels change between black and white four times in turn within one second
- **THEN** each change is a scene change and the rule set fails
- **AND** with 79 pixels no change is a scene change and the rule set passes

#### Scenario: A frame without an exact 80 percent

- **WHEN** 40 of the 49 pixels of a seven by seven frame change in the same way
- **THEN** each change is a scene change
- **AND** with 39 pixels, where 80% are 39.2, none is

#### Scenario: A change of exactly 40 cd/m2

- **WHEN** a frame of 16-bit sRGB content changes between grey 407 and grey 31,789, exactly 40
  cd/m2 apart
- **THEN** no change is a scene change
- **AND** between grey 522 and grey 31,799, one unit further apart, each change is one

### Requirement: More than three scene changes within one second break the limit

Under rule 2, scene changes SHALL be counted like the transitions of a pixel: consecutive scene
changes in one direction are one run while each comes less than one second after the one before,
a run counts once at its first scene change, and the rule set SHALL fail at a frame when more than
three runs began within one second. The failure SHALL name rule 2 and the limit on scene changes.
This is an interpretation, recorded in ADR 0050 and ADR 0157.

#### Scenario: Three scene changes within one second

- **WHEN** the whole frame changes between black and white three times within one second
- **THEN** the rule set passes

#### Scenario: Four scene changes within one second

- **WHEN** it changes four times in turn within one second
- **THEN** the rule set fails for scene changes, with 4 in the failure
- **AND** with the fourth exactly one second after the first, it passes

#### Scenario: Four steps in one direction

- **WHEN** the whole frame goes from black to white in four steps of more than 40 cd/m2 each and
  back to black in one
- **THEN** the rule set passes, because the four steps up are one run

#### Scenario: A step up one second after the last step up

- **WHEN** the whole frame steps up by more than 40 cd/m2, steps up again exactly one second
  later and then changes three more times in turn, two frames apart, at 30 frames per second
- **THEN** the second step up starts a run, the first of four within one second, and the rule set
  fails for scene changes
- **AND** with the second step up 29 frames after the first, it continues the first run, three
  runs follow, and the rule set passes

#### Scenario: Flashing that breaks both rules

- **WHEN** the whole frame changes between black and white seven times in turn within one second
- **THEN** the rule set fails for scene changes from the fourth change and for the strength of
  the relaxed tier from the seventh

#### Scenario: Other frame rates

- **WHEN** four scene changes span 23 frames at 24 frames per second, 59 frames at 60, or 29
  frames at 30,000/1,001
- **THEN** the rule set fails
- **AND** with one frame more at each rate it passes

### Requirement: SDR video is measured on a BT.1886 display

Note 1 of the guideline sets the nominal peak of an SDR signal to 200 cd/m2, as ITU-R BT.1702
does. For SDR video, the rule set SHALL use the BT.1886 photometric model with white at 200
cd/m2. This is an interpretation, recorded in ADR 0042.

#### Scenario: 10-bit code values around 20 cd/m2

- **WHEN** half of a frame of 10-bit narrow-range SDR video changes seven times within one second
  between code value 64 and code value 400, which is 20.06 cd/m2
- **THEN** the rule set passes with a warning
- **AND** with code value 399, 19.91 cd/m2, it passes without one

#### Scenario: 10-bit code values around 40 cd/m2

- **WHEN** the brighter code value is 512, which is 40.003 cd/m2
- **THEN** the rule set fails for the strength of the relaxed tier, and four such changes of the
  whole frame within one second fail for scene changes
- **AND** with code value 511, 39.79 cd/m2, the seven changes pass with a warning and the four
  pass

#### Scenario: 8-bit code values above 160 cd/m2

- **WHEN** half of a frame of 8-bit narrow-range SDR video changes seven times within one second
  between code value 217, which is 162.80 cd/m2, and code value 227, 20.12 cd/m2 above it
- **THEN** the rule set passes with a warning
- **AND** between code values 216 and 226, which are 19.98 cd/m2 apart, it passes without one

#### Scenario: A strong change above nominal white

- **WHEN** half of a frame of 8-bit narrow-range SDR video changes seven times within one second
  between code value 235, nominal white at 200 cd/m2, and code value 255, 46.67 cd/m2 above it
- **THEN** the rule set fails for the strength of the relaxed tier, although the change is less
  than a quarter of the darker state, and four such changes of the whole frame within one second
  fail for scene changes
- **AND** between code value 216, 160.86 cd/m2, and code value 235, 39.14 cd/m2 above it, the
  seven changes pass with a warning

### Requirement: PQ and HLG content gets the guideline's reading for HDR content

The guideline restates its limits for HDR video that contains regions above 200 cd/m2. The rule
set SHALL apply that reading to PQ and HLG content once one pixel of a frame it measures goes
above 200 cd/m2, and the limits for SDR content to all other content. One pixel counts as a
region. This is an interpretation, recorded in ADRs 0050 and 0211, and a result that used the
reading for HDR content lists it as `hdr-reading-for-pq-and-hlg-content`.

#### Scenario: What a result on PQ content lists

- **WHEN** a video with the PQ transfer function and a pixel above 200 cd/m2 is analysed
- **THEN** the result lists `hdr-reading-for-pq-and-hlg-content`
- **AND** it does not list `percentages-are-shares-of-the-sdr-peak`, which a result on sRGB
  content or SDR video lists

#### Scenario: PQ content up to 200 cd/m2

- **WHEN** half of a frame of 10-bit PQ content changes seven times within one second between
  code value 561, 178.61 cd/m2, and code value 571, 199.30 cd/m2, and no pixel goes above 200
  cd/m2
- **THEN** each change is a transition, 20 cd/m2 or more, and the rule set passes with a warning
- **AND** with one pixel at code value 940 throughout, no change is one, because it is not more
  than 1/8 of the darker state

#### Scenario: HLG content up to 200 cd/m2

- **WHEN** half of a frame of 10-bit HLG content changes seven times within one second between
  code value 698, 173.23 cd/m2, and code value 714, 193.49 cd/m2, and no pixel goes above 200
  cd/m2
- **THEN** the rule set passes with a warning
- **AND** with one pixel at code value 720, 201.74 cd/m2, throughout, it passes without one

#### Scenario: A pixel of exactly 200 cd/m2

- **WHEN** the same PQ flashing has one pixel at (594, 569, 324), exactly 200 cd/m2, throughout
- **THEN** the rule set passes with a warning
- **AND** with the pixel at (679, 381, 617), one unit of 1/65,536 cd/m2 brighter, it passes
  without one

#### Scenario: HLG colours nearest to 200 cd/m2

- **WHEN** the same HLG flashing has one pixel at (69, 778, 643), 13,107,198 units, throughout
- **THEN** the rule set passes with a warning
- **AND** with the pixel at (131, 767, 803), 13,107,202 units, it passes without one; no 10-bit
  HLG colour is exactly 200 cd/m2

#### Scenario: A bright pixel outside a time range and its margins

- **WHEN** a PQ video shows a pixel at code value 940 in its first second only and the flashing
  between code values 561 and 571 from 8 s on, and the analysis is limited to a range from 8 s,
  whose margin before starts after that second
- **THEN** the rule set passes with a warning
- **AND** the analysis of the whole video passes without one

#### Scenario: A change that ends above 200 cd/m2

- **WHEN** half of a frame of 10-bit PQ content changes seven times within one second between
  code value 562, 180.58 cd/m2, and code value 572, 201.49 cd/m2
- **THEN** no change is a transition, because the brighter state brings the reading for HDR
  content

#### Scenario: Below a darker state of 160 cd/m2

- **WHEN** the darker code value is 551, 159.97 cd/m2, and the brighter one 562, 20.61 cd/m2
  above it
- **THEN** the rule set passes with a warning whether or not a pixel goes above 200 cd/m2

#### Scenario: A bright pixel in the last frame only

- **WHEN** the PQ flashing between code values 561 and 571 is followed by a frame with one pixel
  at code value 940
- **THEN** the rule set passes without a warning, as it would had the pixel shown from the start

### Requirement: The numbers follow from the brightest pixel as if known from the start

The verdict under the guideline SHALL be the one an analysis would give that knew the brightest
pixel from the first frame: a pixel above 200 cd/m2 in the last frame decides for the frames
before it. ADR 0211 records how the analysis measures both sets of numbers in one pass.

#### Scenario: A bright pixel in the last frame only

- **WHEN** PQ content flashes between 178.61 and 199.30 cd/m2 and only its last frame has a pixel
  above 200 cd/m2
- **THEN** the flashing gets the reading for HDR content and is no relaxed-tier flash

### Requirement: On HDR content a transition is 20 cd/m2 or an eighth of a bright darker state

Under the reading for HDR content, a change SHALL count as a transition when the darker state is
below 160 cd/m2 and the brighter state exceeds it by 20 cd/m2 or more, or when the darker state
is 160 cd/m2 or more and the change is more than 1/8 of the darker state. An eighth of the darker
state is a Michelson contrast of 1/17, so the critical difference equals the one of ITU-R
BT.1702-3 for HDR content.

#### Scenario: PQ, 20 cd/m2 above black

- **WHEN** half of a frame of 10-bit PQ content changes seven times within one second between
  code value 64 and code value 377, which is 20.07 cd/m2
- **THEN** the rule set passes with a warning
- **AND** with code value 376, 19.80 cd/m2, it passes without one

#### Scenario: PQ, an eighth of 1,000 cd/m2

- **WHEN** the darker code value is 723, which is 1,004.19 cd/m2, and the brighter one 735,
  1,138.60 cd/m2, more than the 1,129.72 that are an eighth above the darker state
- **THEN** the rule set passes with a warning
- **AND** with code value 734, 1,126.75 cd/m2, it passes without one, although the change is
  122.56 cd/m2

#### Scenario: PQ, exactly an eighth at exactly 160 cd/m2

- **WHEN** half of a frame of 10-bit narrow-range PQ content in BT.2020 primaries flashes between
  the colours (398, 495, 768), exactly 160 cd/m2, and (516, 576, 545), exactly 180 cd/m2
- **THEN** no change is a transition
- **AND** between (451, 578, 348) and (570, 550, 624), each one unit of 1/65,536 cd/m2 darker,
  each change is one, because the darker state is below 160 cd/m2 and the change is 20 cd/m2

#### Scenario: HLG, 20 cd/m2 above black

- **WHEN** half of a frame of 10-bit HLG content changes seven times within one second between
  code value 64 and code value 362, which is 20.12 cd/m2
- **THEN** the rule set passes with a warning
- **AND** with code value 361, 19.96 cd/m2, it passes without one

#### Scenario: HLG, an eighth of a bright darker state

- **WHEN** the darker code value is 800, which is 356.30 cd/m2, and the brighter one 817, 403.05
  cd/m2, more than the 400.84 that are an eighth above the darker state
- **THEN** the rule set passes with a warning
- **AND** with code value 816, 400.13 cd/m2, it passes without one

#### Scenario: Stages shared with ITU-R BT.1702-3

- **WHEN** PQ or HLG content is analysed against ITU-R BT.1702-3 and the NHK/JBA guideline
- **THEN** one detection stage finds the luminance transitions of both

### Requirement: On HDR content a strong change is a share of a bright darker state

On PQ and HLG content, the strength limit of the relaxed tier and of scene changes SHALL be more
than 40 cd/m2 for a darker state below 160 cd/m2 and more than 1/4 of the darker state from 160
cd/m2 on, as the guideline's reading for HDR content states for both. For a run of the relaxed
tier, the darker state is the lower of the luminance before the run and the luminance of its
member.

#### Scenario: PQ, 40 cd/m2 above black

- **WHEN** half of a frame of 10-bit PQ content changes seven times within one second between
  code value 64 and code value 432, which is 40.35 cd/m2
- **THEN** the rule set fails for the strength of the relaxed tier, and four such changes of the
  whole frame within one second fail for scene changes
- **AND** with code value 431, 39.86 cd/m2, the seven changes pass with a warning and the four
  pass

#### Scenario: PQ, a quarter of 1,000 cd/m2

- **WHEN** the darker code value is 723, which is 1,004.19 cd/m2, and the brighter one 745,
  1,264.19 cd/m2, more than the 1,255.24 that are a quarter above the darker state
- **THEN** the rule set fails for the strength of the relaxed tier, and four such changes of the
  whole frame within one second fail for scene changes
- **AND** with code value 744, 1,251.04 cd/m2, the seven changes pass with a warning and the four
  pass, although the change is 246.84 cd/m2

#### Scenario: PQ, both sides of 160 cd/m2

- **WHEN** the darker code value is 551, which is 159.97 cd/m2
- **THEN** the seven changes break the strength limit with code value 572, 201.49 cd/m2, and stay
  within it with code value 571, 199.30 cd/m2
- **AND** from code value 552, which is 161.75 cd/m2, they break it with code value 573, 203.70
  cd/m2, and stay within it with code value 572

#### Scenario: HLG, a quarter of a bright darker state

- **WHEN** half of a frame of 10-bit HLG content changes seven times within one second between
  code value 800, which is 356.30 cd/m2, and code value 831, 446.35 cd/m2, more than the 445.37
  that are a quarter above the darker state
- **THEN** the rule set fails for the strength of the relaxed tier, and four such changes of the
  whole frame within one second fail for scene changes
- **AND** with code value 830, 443.10 cd/m2, the seven changes pass with a warning and the four
  pass

#### Scenario: HLG, 40 cd/m2 below 160 cd/m2

- **WHEN** the darker code value is 616, which is 100.29 cd/m2, and the brighter one 667, 40.002
  cd/m2 above it
- **THEN** the rule set fails for the strength of the relaxed tier
- **AND** with code value 666, 139.35 cd/m2, it passes with a warning

### Requirement: HDR content is measured at the peaks of note 1

Note 1 of the guideline sets the nominal peak of an HLG signal to 1,000 cd/m2 and of a PQ signal
to 10,000 cd/m2. The rule set SHALL measure PQ content at the luminance the PQ curve codes and
HLG content on a display with its peak at 1,000 cd/m2, as ITU-R BT.1702-3 does, and a result
SHALL name that photometric model. Red flashes on PQ and HLG content SHALL fail as on SDR
content, without a relaxed tier.

#### Scenario: The interpretations of a verdict on PQ content

- **WHEN** PQ content with a pixel above 200 cd/m2 is analysed against the rule set
- **THEN** the result names the PQ model and lists `pq-at-its-absolute-luminance` first and
  `hdr-reading-for-pq-and-hlg-content` second, and it does not list
  `percentages-are-shares-of-the-sdr-peak`
- **AND** without such a pixel it lists `pq-at-its-absolute-luminance` first and
  `percentages-are-shares-of-the-sdr-peak` second

#### Scenario: The interpretations of a verdict on HLG content

- **WHEN** HLG content with a pixel above 200 cd/m2 is analysed against the rule set
- **THEN** the result names the HLG model and lists `hlg-on-a-1000-cd-m2-display` first and
  `hdr-reading-for-pq-and-hlg-content` second
- **AND** without such a pixel it lists `hlg-on-a-1000-cd-m2-display` first and
  `percentages-are-shares-of-the-sdr-peak` second

#### Scenario: Red flashes of PQ content

- **WHEN** half of a frame of 10-bit PQ content in BT.2020 primaries changes seven times within
  one second between the saturated red (600, 300, 300) and (544, 457, 311), 0.20000012 away on the
  u'v' diagram and within 8 cd/m2 of the red
- **THEN** the rule set fails for red flashes
- **AND** with (552, 466, 211), 0.19999989 away, it passes without a warning

### Requirement: Regular patterns over ITU-R's area limits break rule 3

Under rule 3 of the NHK/JBA guideline, with the numbers of ITU-R BT.1702-3 as ADR 0093 records,
a regular pattern SHALL fail when it has six or more light-dark pairs of stripes and has been on
screen for 0.5 s or longer. A stationary pattern SHALL fail over 40% of the frame and a changing
one over 25%. Stripes SHALL count when they differ by the guideline's flash critical difference.
The pattern-analysis capability says which stripes count.

#### Scenario: Still stripes over the whole frame

- **WHEN** still upright stripes with a period of 20 pixels fill the frame for 16 frames at 30
  frames per second
- **THEN** the video fails with one stationary pattern failure under the clause "rule 3, with
  the numbers of ITU-R BT.1702-3", and the result lists the interpretation
  `nhk-jba-pattern-numbers-from-itu-r`

#### Scenario: Exactly 40% and just over

- **WHEN** still upright stripes with a period of 20 pixels cover 1,024 by 810 pixels of a 1920
  by 1080 frame, exactly 40%, or 1,025 by 810, 40.04%
- **THEN** the first passes and the second fails

#### Scenario: A pattern that reverses its contrast

- **WHEN** stripes that reverse their contrast every 8 frames cover 648 by 800 pixels, exactly
  25%, or 649 by 800, 25.04%
- **THEN** the first passes and the second fails

#### Scenario: SDR video on a BT.1886 display

- **WHEN** 8-bit SDR video stripes alternate between code values 16 and 99, 19.49 cd/m2 apart on
  a BT.1886 display, or 16 and 100, 20.06 cd/m2 apart
- **THEN** the first passes and the second fails

#### Scenario: Bright SDR video stripes

- **WHEN** 8-bit SDR video stripes alternate between code value 216, 160.86 cd/m2 on a BT.1886
  display, and code value 235 over the whole frame
- **THEN** the video fails under NHK/JBA and passes under ITU-R BT.1702-3, Ofcom and ISO
  9241-391

#### Scenario: Bright HDR stripes need a contrast of more than 1/17

- **WHEN** 10-bit PQ stripes alternate between grey 723, 1,004.19 cd/m2, and grey 735, a
  Michelson contrast of 0.0627, over the whole frame
- **THEN** the video fails, and between grey 723 and grey 734, a contrast of 0.0575, it passes,
  as under ITU-R BT.1702-3

#### Scenario: Half a second

- **WHEN** stripes over 50.4% of a frame at 30 frames per second are shown for 14 frames, then
  black
- **THEN** the video passes with the warning for a short pattern, and shown for 15 frames it
  fails

### Requirement: The rule set states its edition, and its analysis version starts at 1 and follows ADR 0032

The rule set SHALL name its standard as "NHK/JBA guideline" and its edition as "revision of 1 April
2020". Its analysis version SHALL go up with every change that could alter a verdict against this
guideline, as ADR 0032 and ADR 0329 record, and `crates/seizurecheck-core/tests/rule_set.rs` pins
the current number. Version 1 is the first release's, as ADR 0329 records.

#### Scenario: The current analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names the NHK/JBA guideline, revision of 1 April 2020, the analysis version
  that `crates/seizurecheck-core/tests/rule_set.rs` pins

### Requirement: Content that states a display gamma of 2.2 is measured with a 2.2 power

Note 1 of the guideline sets the nominal peak of an SDR signal to 200 cd/m2, as ITU-R BT.1702 does.
For content that states a display gamma of 2.2, the rule set SHALL use the 2.2 power photometric
model with white at 200 cd/m2 and black at 0, and SHALL list the interpretation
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

### Requirement: A scene change has a direction only when 80% of the frame goes that way

A scene change SHALL have a direction, rising or falling, when the pixels that go in that
direction are at least 80% of the frame by themselves. Every other scene change SHALL be an
inversion: parts of the picture brighten while others darken, and neither part is 80% of the
frame. This is an interpretation, recorded in ADR 0338.

#### Scenario: Both directions at once

- **WHEN** 50% of the frame goes from black to white while 30% goes from white to black
- **THEN** the frame is a scene change, and it is an inversion
- **AND** with 50% and 29% it is no scene change

#### Scenario: Steps with 80 percent of the frame in one direction

- **WHEN** 80% of a ten by ten frame goes from black to white in four steps of more than
  40 cd/m2, two frames apart, while the other 20% goes from white to black in four such steps
- **THEN** each step is a rising scene change, the four are one run, and the rule set passes
- **AND** with 79% and 21% each step is an inversion and the rule set fails for scene changes

### Requirement: An inversion counts every time

An inversion SHALL begin a run of its own: it continues no scene change before it, and no scene
change after it continues it. This is an interpretation, recorded in ADR 0338.

#### Scenario: Equal parts

- **WHEN** 40% of the frame goes up while 40% goes down, and back, four times within one second
- **THEN** the rule set fails for scene changes
- **AND** with three such changes it passes

#### Scenario: One pixel in a hundred to either side of equal halves

- **WHEN** two parts of a ten by ten frame with 50 and 50, 51 and 49, or 49 and 51 pixels swap
  black and white four times within one second
- **THEN** the rule set fails for scene changes in each of the three
- **AND** with three swaps it passes in each

#### Scenario: Part of the frame stays as it is

- **WHEN** 64% of an 8-bit sRGB frame rises in four steps of more than 40 cd/m2 within one
  second, 16% falls in steps of more than 40 cd/m2 at the same frames and 20% stays black
- **THEN** the rule set fails for scene changes, because the 64% are four in five of the pixels
  that take part and less than 80% of the frame
- **AND** with 80% of the frame rising and 20% black throughout it passes

#### Scenario: A picture that inverts four, six and three times a second

- **WHEN** a checkerboard of two by two squares over the whole frame, a frame split into two
  thirds and one third, or a frame of one level swaps black and white every 6 frames at 24
  frames per second
- **THEN** the rule set fails for scene changes for each of the three pictures
- **AND** every 4 frames it fails for each, and every 8 frames it passes for each

#### Scenario: A scene change in one direction after an inversion

- **WHEN** one half of the frame rises while the other falls, then both halves rise twice, fall
  to black and rise to white, two frames apart
- **THEN** the inversion, the run of two rises, the fall and the last rise are four runs and the
  rule set fails for scene changes
- **AND** with a rise of both halves in place of the inversion, the three rises are one run and
  the rule set passes

#### Scenario: An inversion after a scene change in one direction

- **WHEN** both halves of the frame rise, then one rises while the other falls, then both rise
  and both fall to black, two frames apart
- **THEN** the rise, the inversion, the second rise and the fall are four runs and the rule set
  fails for scene changes
- **AND** with a rise of both halves in place of the inversion, the rule set passes

### Requirement: Content that states a display gamma of 2.8 is measured with a 2.8 power

Note 1 of the guideline sets the nominal peak of an SDR signal to 200 cd/m2, as ITU-R BT.1702 does.
For content that states a display gamma of 2.8, the rule set SHALL use the 2.8 power photometric
model with white at 200 cd/m2 and black at 0, and SHALL list the interpretation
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

### Requirement: An inversion counts however long it takes

Rule 2 of the guideline, revised on 1 April 2020, limits inversions with strong contrast and abrupt
scene changes, and asks for an abrupt change of the scene changes alone. An inversion of the picture
SHALL therefore count with the scene changes however long it takes. This is an interpretation,
recorded in ADR 0530, and a result lists it as `an-inversion-counts-however-long-it-takes`.

#### Scenario: Four inversions a second in two steps

- **WHEN** the two halves of the frame swap black and 42.45 cd/m2 every 6 frames at 24 frames per
  second, over 20.92 cd/m2, in two steps 125 ms apart
- **THEN** the rule set fails for scene changes from the second step of the fourth swap
- **AND** every 8 frames it passes

#### Scenario: Four inversions a second in three steps

- **WHEN** the two halves swap black and 111.67 cd/m2 every 6 frames at 24 frames per second in three
  steps 83 ms apart
- **THEN** the rule set fails for scene changes

### Requirement: A slow change of the picture has the strength and the area of a scene change

A frame SHALL hold a slow change of the picture when at least 80% of its pixels have a transition
between turning points that is stronger than the strength limit. The change SHALL go on while at
least 80% of the frame goes the same way as before, pixel by pixel. A slow inversion and a scene
change SHALL count once when the change between them does not pause for 66 ms, and twice when it does.

#### Scenario: The strength of a slow inversion

- **WHEN** two halves of the frame swap black and 40.31 cd/m2 four times within a second, in two
  steps 100 ms apart
- **THEN** the rule set fails for scene changes
- **AND** with 39.61 cd/m2 it passes

#### Scenario: The area of a slow inversion

- **WHEN** 40% and 40% of the frame swap in this way
- **THEN** the rule set fails for scene changes
- **AND** with 40% and 39% it passes

#### Scenario: Dissolves that pass the strength slowly and then within 66 ms

- **WHEN** the two halves of the frame swap black and white three times within a second at 24 frames
  per second, each time in a linear dissolve of six frames
- **THEN** the rule set passes
- **AND** with four swaps it fails for scene changes
- **AND** with one swap every eight frames it passes

#### Scenario: A scene change long after a slow inversion

- **WHEN** the two halves of the frame swap within one frame, then half of the way back in two steps
  100 ms apart, the rest of the way within one frame 267 ms later, and again within one frame, at 30
  frames per second and with more than 40 cd/m2 each time
- **THEN** the rule set fails for scene changes from the last of the four

### Requirement: A slow change counts when it undoes the change before it

A slow change SHALL be an inversion when at least 80% of the frame goes the other way than in the
change of the picture before it and neither direction is 80% of the frame. The change it undoes SHALL
count too, at its own frame, unless one direction is 80% of it. No other slow change SHALL count.

#### Scenario: A slow change in one direction

- **WHEN** 80% of the frame goes one way and 20% the other in each of four slow changes, each of which
  undoes the one before
- **THEN** the rule set passes
- **AND** with 79% and 21% it fails for scene changes

#### Scenario: Slow changes to new pictures

- **WHEN** the picture changes four times within a second in two steps 100 ms apart, and in each
  change half of the pixels go on the way they went before
- **THEN** the rule set passes
- **AND** with each change in one step it fails for scene changes

### Requirement: A failure of slow inversions names its interpretation

A failure that only slow inversions bring above the limit SHALL rest on
`an-inversion-counts-however-long-it-takes`.

#### Scenario: What a failure of slow inversions rests on

- **WHEN** only slow inversions bring the count above three
- **THEN** the failure rests on `an-inversion-counts-however-long-it-takes`
- **AND** a failure of four scene changes within 66 ms does not

### Requirement: A flash that moves has the limits of rule 1 (3)

Rule 1 of the revision of 1 April 2020 names no exception for an object that moves. So a flash that moves with more than
three flashes within one second SHALL pass only when it has at most five, changes by 40 cd/m2 or less, lasts no more
than 2 seconds in a row and holds no red transition within the second. On PQ and HLG content the change SHALL have the
strength limit of the reading for HDR content. This is an interpretation, recorded in ADR 0600.

#### Scenario: A strong flash that moves

- **WHEN** a patch over 30% of the frame moves and changes seven to ten times within a second between black and white
- **THEN** the rule set fails under rule 1 (3) from the seventh change on, for more than six changes
- **AND** with six changes it passes without a warning

#### Scenario: A gentle flash that moves

- **WHEN** the patch changes seven to ten times within a second between two greys 24.11 cd/m2 apart
- **THEN** the rule set passes with the warning of the relaxed tier
- **AND** with eleven changes it fails for more than ten changes

#### Scenario: The strength on both sides of the limit

- **WHEN** seven changes of the patch are of exactly 40 cd/m2
- **THEN** the rule set passes with the warning, and at 1/65,536 cd/m2 more it fails

#### Scenario: The strength on HDR content

- **WHEN** seven changes of the patch start from a darker state of 1,004.19 cd/m2 in PQ content
- **THEN** the rule set passes with the warning for a brighter state of 1,251.04 cd/m2, and fails for one of
  1,264.19 cd/m2, more than a quarter above the darker one

#### Scenario: The duration on both sides of the limit

- **WHEN** the gentle patch changes at every third frame at 30 frames per second, from frame 3 to frame 63
- **THEN** the rule set passes with the warning, and with a first change at frame 2 it fails at frame 63

#### Scenario: Vivid red in the patch

- **WHEN** one of the 1,000 columns, within the gentle patch, changes to and from a saturated red
- **THEN** the rule set fails for more than six changes
- **AND** when the only red transitions are outside the patch or older than one second, it passes with the warning

#### Scenario: A light that comes on elsewhere

- **WHEN** another 29% of the frame turns white and stays white at the third change of the gentle patch
- **THEN** the rule set passes with the warning
