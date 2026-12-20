## MODIFIED Requirements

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

### Requirement: Fast red flashes merge like fast luminance flashes

For ISO 9241-391:2016 clause 5.2.3 c), seizurecheck SHALL apply both counts to red flashes
independently of luminance flashes. For gradual red changes the upper bound uses crossing
dates. The seven qualifying changes still need their origins in the second, as in ADR 0456.

#### Scenario: Red and grey frames in turn at 144 frames per second

- **WHEN** the red primary and grey 127 alternate across the frame for a second and a half at 144 fps
- **THEN** the onset fails and the result lists the interpretation `fast-flashes-merge`
