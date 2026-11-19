## MODIFIED Requirements

### Requirement: A tile is changing when the edges of its neighbourhood turn

A tile SHALL be changing when its neighbourhood edges move one way and later the other,
however long apart, in one frame or over 0.5 s, or its stripes have no end nearer than 255
samples. It SHALL NOT flow unless edges moved with its flips within 0.5 s. ADR 0167 and
ADR 0220 record these interpretations; the pattern model's Motion section specifies them.
ADR 0269 additionally governs retained instantaneous reversals.

#### Scenario: Stripes that oscillate once a second over a quarter of the frame

- **WHEN** upright stripes with a period of 40 pixels cover 325 by 400 pixels of a 960 by 540
  frame, 25.08% of it, and move to and fro by up to half a pixel each way once a second, at
  every frame rate of the tests, from 24,000/1,001 to 120 frames per second
- **THEN** the video fails under the four rule sets

#### Scenario: Stripes that oscillate once a second over exactly a quarter of the frame

- **WHEN** the same stripes cover 324 by 400 pixels, exactly 25% of the frame
- **THEN** the video passes under the four rule sets

#### Scenario: Two moves more than half a second apart

- **WHEN** upright stripes with a period of 8 or 40 pixels over 30.6% of a 640 by 360 frame move
  forward by one pixel and, 1.5 s later, back
- **THEN** the video fails under the four rule sets, and it passes when the stripes do not move
  back

#### Scenario: Stripes that change width in place

- **WHEN** the light stripes of upright stripes with a period of 20 or 120 pixels over 1,440 by
  720 pixels of a 1920 by 1080 frame grow by up to 1, 2 or 5 pixels on each side and shrink
  back once every 10 frames
- **THEN** the whole pattern, 1,036,800 pixels, is a changing pattern under ITU-R BT.1702-3

#### Scenario: A pattern that zooms in and out

- **WHEN** upright stripes with a period of 20, 48 or 120 pixels between code values 120 and 60
  over 30.6% of a 1920 by 1080 frame are scaled about the middle of the pattern so that its sides
  move by up to 5 or 10 pixels and back once every 10 or 30 frames, with edges drawn to a
  fraction of a pixel
- **THEN** the video fails under the four rule sets

#### Scenario: Halves that move opposite ways

- **WHEN** the upper half of upright stripes with a period of 20 or 120 pixels over 30.6% of the
  frame jumps a pixel forward while the lower half jumps a pixel back, and both return 15 frames
  later
- **THEN** the video fails under the four rule sets

#### Scenario: Bands that move opposite ways

- **WHEN** upright stripes with a period of 120 pixels over 30.6% of the frame are cut into level
  bands of 24 or 48 rows, every other band jumps a pixel forward while the bands between jump a
  pixel back, and all return 15 frames later
- **THEN** the video fails under the four rule sets

#### Scenario: A turn is read for half a second

- **WHEN** the left and right halves of upright period-10 stripes over 31.25% of a 960 by 540
  frame each move one pixel and return more than half a second later, with the two returns
  less than half a second apart or exactly half a second apart
- **AND** both observed reversals retain the support needed for extra lifetime
- **THEN** the video MUST fail in both cases, because the former half-second boundary is
  inside the extended lifetime

#### Scenario: A supported observed turn is read for one second

- **WHEN** the left and the right half of upright stripes with a period of 10 pixels over
  31.25% of a 960 by 540 frame each move a pixel and, more than 0.5 s later, back, the right
  half later than the left, at every frame rate of the tests and at variable frame times
- **AND** both observed reversals retain their corresponding stripe support
- **THEN** the video fails when the frame after the right half's move back started less than
  1 s after the frame after the left half's, and passes when it started 1 s after it

#### Scenario: A slow pan across slanted stripes

- **WHEN** stripes with a period of 12 pixels at 30 degrees over a whole 640 by 360 frame pan
  by 0.6 periods a second for 1.5 s, at every frame rate of the tests and at variable frame
  times
- **THEN** the video passes under the four rule sets with a warning of a flowing pattern

#### Scenario: A pan across stripes halfway between two scan directions

- **WHEN** stripes with a period of 12 pixels turned by 22.5 degrees, halfway between the rows
  and a diagonal, or by the same angle the other way, pan by one pixel a frame over a whole 1920
  by 1080 frame
- **THEN** the video passes under the four rule sets with a warning of a flowing pattern

#### Scenario: Stripes wider than the frame map reaches

- **WHEN** stripes 540 pixels wide beside stripes of 40 over 37.0% of a 3840 by 2160 frame, on a
  screen of 1,600 by 900 mm seen from 5,760 mm, move to and fro by 2 pixels every 10 frames
- **THEN** the video fails under the four rule sets, and it passes when the stripes stay

#### Scenario: Still fine stripes with soft edges under noise

- **WHEN** still upright stripes with a period of 8 pixels between code values 120 and 60, each
  edge a ramp 2 pixels wide, cover half of the frame under noise with a standard deviation of
  2.8 code values
- **THEN** the video fails under the four rule sets, under ITU-R BT.1702-3 as a stationary
  pattern with no changing failure, and no part of the pattern flows

#### Scenario: A still pattern whose edges get sharper and softer

- **WHEN** still upright stripes with a period of 20 pixels between code values 120 and 60, or
  255 and 0, cover 30.6% of the frame for 60 frames, and the pixels on either side of each edge
  lie a quarter of the way to the other stripe's code value in the first 15 frames of every 30
  and at their own stripe's value in the rest
- **THEN** the video passes under the four rule sets, because the middle between the two stripes
  stays where it is, as ADR 0207 records

#### Scenario: Slanted stripes that move too few edges in a frame

- **WHEN** stripes at 30 degrees over 1,440 by 720 pixels of a 1920 by 1080 frame move to and
  fro, with a period of 20 pixels by half a pixel each way once a second, or with a period of
  120 pixels by a pixel each way once in 3 seconds
- **THEN** all but a hundredth of the pattern is a changing pattern under ITU-R BT.1702-3

#### Scenario: Sampled diagonal boundaries reverse at different times

- **WHEN** black and white stripes at 45 degrees with period 120 pixels occupy a 1008 by 720
  rectangle at column and row 96 of a 1920 by 1080 frame, on grey 128, and oscillate by half a
  pixel each way with a 60-frame triangle cycle for 150 frames at 30 frames per second
- **THEN** all four pattern rule sets MUST report an actual changing-pattern failure with
  area greater than 518400 pixels

## ADDED Requirements

### Requirement: Extra turn memory retains the observed stripe support

Eligible instantaneous reversals MUST be readable while the frame after their observation lies
in the preceding second. Opposite observations MUST use the same direction, edge kind and scope,
with continuous bidirectional support correspondence from the earlier observation through each
read. A break MUST end eligibility; returning support or aggregate refresh MUST NOT renew it.
Aggregate and pulse marks keep 0.5 s. ADR 0269 records a geometric interpretation, not semantic
scene identity.

#### Scenario: A surviving fragment beside replacement stripes

- **WHEN** the scanner admits new row-primary stripe intervals after part of a tile's original
  support disappears, while another row-primary fragment stays unchanged
- **THEN** the new intervals MUST NOT inherit extra lifetime from the old reversal
- **AND** the legacy half-second path retains its existing behavior

#### Scenario: A stripe crosses the vote-region boundary

- **WHEN** corresponding complete stripe intervals cross the fixed vote-region edge within the
  existing correspondence tolerance and remain uniquely matched in both directions
- **THEN** that boundary crossing alone MUST NOT break extra eligibility
- **AND** the vote region MUST NOT expand

#### Scenario: Different kinds or scopes supply opposite votes

- **WHEN** opposite observations use different edge kinds or different selected scopes
- **THEN** those observations MUST NOT combine into a reversal with extra lifetime

#### Scenario: A neighbourhood observation interrupts an own-tile pair

- **WHEN** an own-tile observation is followed by a neighbourhood observation and then an
  opposite own-tile observation of the original edge kind and direction
- **AND** the own-tile support corresponds continuously throughout
- **THEN** the own-tile observations MUST form an eligible reversal with extra lifetime

#### Scenario: A neighbourhood event follows an own-tile event

- **WHEN** a continuously supported own-tile reversal is followed by a neighbourhood reversal
  along the same direction, then correspondence breaks only in a neighbour
- **THEN** the neighbourhood event MUST lose extra eligibility
- **AND** the own-tile event MUST remain readable until its original expiry while its own
  support still corresponds

#### Scenario: A pulse aggregate refreshes without a new observed reversal

- **WHEN** an old pulse refreshes an aggregate mark after its original stripes are replaced
- **THEN** the refresh MUST NOT create or renew extra observed-turn lifetime

### Requirement: Pattern range context includes finite turn retention

Computed range margins MUST include at least the pattern time on screen plus the longest finite
motion retention. They MUST preserve any larger flash margin and the from-start policy.
Pattern results at a range boundary retain the documented dependence on earlier observations;
this finite margin does not establish whole-video equivalence for arbitrary pattern history.

#### Scenario: A custom pattern exposure determines the finite margin

- **WHEN** a rule set has a 2.5-second pattern exposure, one-second turn retention and smaller
  finite flash context, with from-start disabled
- **THEN** its computed margin before the range MUST be 3.5 seconds

#### Scenario: All relevant observations are supplied

- **WHEN** fixed or variable timestamps place both opposing observations and their continuous
  stripe support inside the supplied context before the selected range
- **THEN** the range MUST retain the corresponding whole-analysis failure endpoints clipped
  to the selected frames
