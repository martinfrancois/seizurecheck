## MODIFIED Requirements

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
- **THEN** WCAG fails for red flashing alone, and the other four rule sets without a relaxed
  tier pass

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

- **WHEN** a video at 30 fps repeats cyan, the red primary and two frames of (204,78,78), which
  is 0.1115 from the red primary and no saturated red
- **THEN** WCAG fails for red flashing, because the red is a peak of the share and the cyan the
  next valley
- **AND** the other four rule sets without a relaxed tier pass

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
