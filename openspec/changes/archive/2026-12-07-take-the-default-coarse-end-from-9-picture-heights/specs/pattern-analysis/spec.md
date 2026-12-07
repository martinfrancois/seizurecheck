## ADDED Requirements

### Requirement: The default band takes each end from the distance that is strict for it

Without a stated viewing condition the analysis core SHALL take the fine end of the band from
3.2 picture heights of the 1920 by 1080 display and the coarse end from 9 picture heights, so
that a stripe pair counts when it is between 0.41 and 18.5 cycles per degree from some distance
between the two. Under a stated viewing condition both ends SHALL come from the stated distance.
This is an interpretation, recorded in ADR 0339.

#### Scenario: Coarse stripes without a stated viewing condition

- **WHEN** still upright black and white stripes of 160 or of 180 pixels a pair fill a 1920 by
  1080 frame for 16 frames at 30 frames per second, with no viewing condition stated
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a stationary pattern
- **AND** with a screen of 480 by 270 mm stated at 864 mm, 3.2 picture heights, each passes

#### Scenario: The pairs bound coarse stripes

- **WHEN** the stripes are 320 pixels a pair, six pairs across the frame, with no viewing
  condition stated
- **THEN** ITU-R, Ofcom and NHK/JBA fail for a stationary pattern and ISO, which needs nine
  pairs, passes
- **AND** with 350 pixels a pair, eleven stripes of which the side of the frame cuts the last,
  the same holds
- **AND** with 384 pixels a pair, ten stripes and five pairs, the four rule sets pass

#### Scenario: Nine pairs under ISO

- **WHEN** the stripes are 214 pixels a pair, nine pairs across the frame, with no viewing
  condition stated
- **THEN** ITU-R, Ofcom, ISO and NHK/JBA each fail for a stationary pattern
- **AND** with 240 pixels a pair, eight pairs, ISO passes and the other three fail for a
  stationary pattern

#### Scenario: Other frame sizes

- **WHEN** still upright stripes of 80 pixels a pair fill a 640 by 360 frame, or still level
  stripes of 300 pixels a pair fill a 1080 by 1920 frame, with no viewing condition stated
- **THEN** ITU-R, Ofcom and NHK/JBA fail each for a stationary pattern, and ISO passes each
  with fewer than nine pairs
- **AND** the 640 by 360 frame passes the four rule sets from a stated 3.2 picture heights

#### Scenario: The band in pixels

- **WHEN** the band is set up for a 1920 by 1080 frame with no viewing condition stated
- **THEN** it reaches from 835/256 to 105,925/256 pixels a pair, and to 114,615/256 along a scan
  line
- **AND** for the same frame on a screen of 480 by 270 mm seen from 432 mm it reaches from
  417/256 to 18,831/256 pixels a pair, as before

### Requirement: A stripe period says its cycles per degree from each default distance

Without a stated viewing condition a stripe period SHALL carry its cycles per degree from the
nearest default distance and from the farthest one. Under a stated viewing condition it SHALL
carry them from the stated distance alone.

#### Scenario: Stripes of 10 pixels a pair in a 640 by 360 frame

- **WHEN** a pattern failure is found on stripes of 10 pixels a pair in a 640 by 360 frame with
  no viewing condition stated
- **THEN** its period is 2.011 cycles per degree from the nearest distance and 5.655 from the
  farthest
- **AND** with a screen of 480 by 270 mm stated at 864 mm it has the 2.011 alone

## MODIFIED Requirements

### Requirement: Bounded flat stripes can corroborate a change of direction

Under the interpretation in ADR 0281 the pattern check SHALL count a mature pixel as changing where both its row and column place it between locally moving stripe edges on a reversing run. The native map, pair counts, exposure, components and area limits govern admission.

#### Scenario: A line supplies comparable edges

- **WHEN** at least two complete pairs of adjacent constant plateaus alternate between the same two levels at critical contrast and all internal edge positions admit a common pitch under strict one-sample quantization bounds
- **THEN** the observed boundaries delimit a run
- **AND** a third level or failed spacing inequality ends the run

#### Scenario: A bounded interval owns the turn

- **WHEN** successive runs have the same levels, count and polarity order, intersecting feasible pitch, and unique same-polarity boundary matches within one sample in both directions
- **AND** nonzero displacements agree in sign and reverse the previous observed direction
- **THEN** a stripe reads the reversal only if both its ends moved on the incoming or outgoing leg
- **AND** repeated held pictures preserve the observed turn date
- **AND** missing correspondence, conflicting displacement or one second without movement clears the history

#### Scenario: Four-second diagonal oscillation

- **WHEN** a 1008×720 grating at 45 degrees in a 1920×1080 frame oscillates by half a pixel each way with a four-second cycle and a 120-pixel period, under a viewing condition stated as 3.2 picture heights
- **THEN** the four pattern rule sets fail on the changing area

#### Scenario: A stationary center surrounded by moving stripes

- **WHEN** only the outer sixth on each side of the same grating moves
- **THEN** the supplemental reading owns no pixels in the held center and all four standards pass

#### Scenario: A moving stripe next to stationary unequal stripes

- **WHEN** the upper half oscillates while the lower half has stationary unequal stripes whose light plateau changes by one code value
- **THEN** the supplemental reading owns no stationary stripe and all four standards pass

#### Scenario: Local observations expire

- **WHEN** both axes last observed a qualifying turn less than one second ago
- **THEN** the bounded stripe is eligible while its correspondence and local edge movement hold
- **WHEN** a required turn is exactly one second old
- **THEN** that observation contributes no supplemental area

#### Scenario: The wider oscillation stops

- **WHEN** the 1120×720 diagonal grating reverses at frame 60 and freezes at frame 120 in the 30-frame-per-second stop drawing, under a viewing condition stated as 3.2 picture heights
- **THEN** the additional Changing interval covers zero-based frames 64–88 and joins the first historical interval
- **AND** the historical intervals 89–92, 95–96, 99 and 101–104 retain their bounds and no later failure appears

#### Scenario: Report the role of a bounded stripe turn

- **WHEN** bounded stripe turns change mature area at a rule's pair threshold on a reported frame
- **THEN** that rule set lists the interpretation and ADR 0281
- **AND** each failure reports whether it disappears under tile motion alone, independently and with the other evaluated lenient readings

### Requirement: Stationary full-frame stripes with internal texture

Under ADR 0283 the detector SHALL count held full-frame upright or level stripes of equal width when adjacent luminance ranges alternate at critical contrast. The period, pair count and exposure from the first identical picture SHALL meet the detector's configured limits. The stationary observation SHALL preserve native motion and count overlapping areas only once.

#### Scenario: Single-pixel grain inside the stripes

- **WHEN** three identical 640 by 360 frames at 2 fps show alternating ten-pixel stripes with sRGB codes 0 or 100 in each dark stripe and 190 or 255 in each light stripe
- **THEN** all four pattern rules report one stationary failure of 230,400 pixels and 32 pairs from the first frame
- **AND** transposing the picture gives the same observation

#### Scenario: Interior grain produces an extra critical step

- **WHEN** two neighbouring columns inside a dark stripe are uniformly 0 and 100 and the whole stripe retains its original range
- **THEN** the detector still measures the 32 ten-pixel stripe pairs
- **AND** the scan-chains-alone reading removes the stationary failure if the native area stays below the limit

#### Scenario: Native pattern pixels already on screen

- **WHEN** a one-code change in a mature stationary pattern begins a new hold
- **THEN** mature native pixels keep their exposure and do not count toward a short-pattern warning

#### Scenario: Overlap inside a stripe

- **WHEN** a single interior sample destroys the critical separation between two stripe ranges, or each column and row spans both ranges of a checkerboard
- **THEN** the repeated picture supplies no full-frame stationary observation

#### Scenario: A shorter exposure or too few pairs

- **WHEN** the same textured stripes last 499 milliseconds
- **THEN** they have no stationary failure
- **WHEN** they last 500 milliseconds
- **THEN** they count under the stationary limits of rules whose pair threshold they meet

#### Scenario: Other patterns in the same video

- **WHEN** a finer pattern reverses within the stripes or a drift repeats pictures between steps
- **THEN** the detector retains the native changing and flowing observations

#### Scenario: Motion stops on a clipped stripe

- **WHEN** a translating grating stops with part of a stripe at each side and the picture spans an integral number of periods
- **THEN** the held observation starts at the last step and reaches the stationary limit only after its time on screen

#### Scenario: Native scan chains alone

- **WHEN** a reported frame counts the held full-frame pattern at the stationary limit
- **THEN** the rule set lists the interpretation and ADR 0283
- **AND** the failure identifies whether it disappears under scan chains alone, individually and together with the other evaluated readings

#### Scenario: The caller changes the rule

- **WHEN** a caller asks for four stationary pairs and 250 milliseconds on screen
- **THEN** four textured pairs qualify at 250 milliseconds and are too short at 249 milliseconds
- **AND** raising the pair threshold to five excludes those stripes

#### Scenario: A dark stripe crosses the bright-state cutoff

- **WHEN** a caller uses an absolute difference below the cutoff and a contrast ratio at and above it
- **THEN** every observed dark sample must qualify against the dimmest light sample under its branch
- **AND** a level absent from the stripe cannot disqualify it

#### Scenario: The measured period is outside the band

- **WHEN** a 360-pixel-high picture under a viewing condition stated as 3.2 picture heights has nine pairs at a period of 50 pixels
- **THEN** the held observation does not count
- **WHEN** it has nine pairs at a period of 48 pixels
- **THEN** the period is in the band and the repeated picture counts
- **WHEN** a 720-pixel-high picture at the default viewing condition has nine pairs at a period of 2 pixels
- **THEN** the held observation does not count, and at a period of 4 pixels it counts
