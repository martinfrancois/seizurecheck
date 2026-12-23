## MODIFIED Requirements

### Requirement: Stationary full-frame stripes with internal texture

A held picture of upright or level stripes of equal width over the whole frame SHALL count as a stationary pattern when the luminance ranges of neighbouring stripes differ critically, light and dark in turn. The stripe period, the pairs and the time on screen from the first identical picture SHALL meet the rule set's limits. Changing and flowing patterns in the picture SHALL keep their motion, and an area SHALL count once. This is an interpretation, recorded in ADR 0283.

#### Scenario: Single-pixel grain inside the stripes

- **WHEN** three identical 640 by 360 frames at 2 fps show alternating ten-pixel stripes with sRGB codes 0 or 100 in each dark stripe and 190 or 255 in each light stripe
- **THEN** all four pattern rules report one stationary failure of 230,400 pixels and 32 pairs from the first frame
- **AND** transposing the picture gives the same observation

#### Scenario: Interior grain produces an extra critical step

- **WHEN** two neighbouring columns inside a dark stripe are uniformly 0 and 100 and the whole stripe retains its original range
- **THEN** the failure still has 32 stripe pairs of ten-pixel stripes
- **AND** the failure disappears under the lenient reading, which counts only stripes whose edges the pattern check follows along scan lines, if their area stays below the limit

#### Scenario: Native pattern pixels already on screen

- **WHEN** a one-code change begins a new hold at frame 20 of a video at 30 frames per second whose stripes are on screen from its first frame
- **THEN** the failure keeps its onset at the first frame and its start at frame 14, which ends 0.5 s after it, and the new hold draws no short-pattern warning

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
- **THEN** the changing pattern still fails as changing and the drift still counts as flowing

#### Scenario: Motion stops on a clipped stripe

- **WHEN** a translating grating stops with part of a stripe at each side and the picture spans an integral number of periods
- **THEN** the held observation starts at the last step and reaches the stationary limit only after its time on screen

#### Scenario: Native scan chains alone

- **WHEN** a reported frame counts the held full-frame pattern at the stationary limit
- **THEN** the rule set lists the interpretation and ADR 0283
- **AND** the failure says whether it disappears under the lenient reading, alone and together with the other lenient readings seizurecheck evaluates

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
