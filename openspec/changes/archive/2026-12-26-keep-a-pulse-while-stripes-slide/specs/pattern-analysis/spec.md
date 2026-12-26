# pattern-analysis Specification Delta

## REMOVED Requirements

### Requirement: A larger shift needs agreement from adjacent stripes

**Reason**: The overlap with the frame before no longer decides, and the neighbours are found by
their edges.
**Migration**: None. "A sliding stripe keeps its pulse when its neighbours agree" takes its place
and keeps its other scenarios.

## ADDED Requirements

### Requirement: A sliding stripe keeps its pulse when its neighbours agree

Without a match at two samples a stripe of seven or more MUST match the nearest one of its
polarity and direction in the frame before, below half a period, within one sample of width. The
next of its polarity on each side MUST differ in mean level by less than half the critical
difference. Unless both are equal, a pulse MUST NOT count while one of the 15 nearest on a side
lies a critical difference toward the earlier level. Time on screen MUST be tested apart from
the pulse interval (ADR 0509).

#### Scenario: A pan shows a pulse across three samples of movement

- **WHEN** 588 of 1920 columns show period-20 stripes that move three pixels per frame while
  the light stripes go from 255 to 195 and back in ten frames at 15 or 30 frames per second
- **THEN** each of the four pattern checks MUST fail for a changing pattern

#### Scenario: A pan over differently lit panels with a fixed column

- **WHEN** the displayed stripes move three samples per frame and pulse across more than a
  quarter of the frame as a pan replaces part of each panel
- **THEN** the pattern MUST count as changing with or without a fixed column beside it

#### Scenario: A pulse affects only half of the patch

- **WHEN** only the first 294 columns of the 588-column patch pulse at 15 frames per second
- **THEN** the pattern checks MUST pass

#### Scenario: A drift with fixed levels

- **WHEN** the same stripes move three pixels per frame and stay at 255 and 20
- **THEN** the pattern checks MUST pass

#### Scenario: One stripe appears to pulse as others of different levels move past

- **WHEN** the same period-20 stripes move 23 pixels per frame and the light stripes have
  steady levels that vary along the row over ten pairs
- **THEN** the pattern checks MUST pass

#### Scenario: A drifting thin stripe has a changing peak

- **WHEN** stripes in the 588-column patch have three- and four-sample peaks and a gap widens
  as one group moves half a pixel per frame and the other moves one and a half
- **THEN** the pattern checks MUST pass

#### Scenario: Light stripes narrower than their gaps slide and pulse

- **WHEN** the light stripes are 7 of 20 pixels wide, move three or four pixels per frame at 15
  frames per second and go from 255 to 195 and back in ten frames
- **THEN** each of the four pattern checks MUST fail for a changing pattern

#### Scenario: Stripes of two widths slide and pulse

- **WHEN** light stripes of 10 and 9 pixels take turns every 20 pixels, move three pixels per frame
  and pulse in the same way
- **THEN** each of the four pattern checks MUST fail for a changing pattern

#### Scenario: Neighbouring levels differ a little

- **WHEN** light stripes that slide and pulse differ from the next one by 2 code values in most
  places and by 7 in a few, about 4 and 13 cd/m2 near white, as after lossy encoding
- **THEN** each of the four pattern checks MUST fail for a changing pattern
- **AND** with the same differences and no pulse they pass

#### Scenario: A pan over steady stripes that differ little

- **WHEN** the stripes move 23 pixels per frame at 15 frames per second and their steady levels
  differ by 5 code values from one to the next, up and down over ten stripes
- **THEN** the pattern checks MUST pass

#### Scenario: A pan by parts of a pixel over steady stripes that differ little

- **WHEN** the same steady stripes move 42.2 or 37.8 pixels per frame at 60 frames per second
- **THEN** the pattern checks MUST pass

#### Scenario: A pan over stripes whose period is not a whole number of pixels

- **WHEN** steady stripes with a period of 23.5 pixels move 24.6 pixels per frame at 60 frames per
  second and their levels differ by 5 code values from one to the next
- **THEN** the pattern checks MUST pass

#### Scenario: Bright stripes have the same neighbours under every rule set

- **WHEN** neighbouring light stripes above 160 cd/m2 differ by about half the critical difference
- **THEN** NHK/JBA MUST give the same result alone and together with ITU-R

#### Scenario: Seven samples are enough for a stripe

- **WHEN** a stripe seven samples wide shifts three samples and all other conditions hold
- **THEN** the pulse track MUST follow the stripe

#### Scenario: Six samples are too few

- **WHEN** the stripe is six samples wide instead and shifts three samples
- **THEN** the pulse track MUST reset
