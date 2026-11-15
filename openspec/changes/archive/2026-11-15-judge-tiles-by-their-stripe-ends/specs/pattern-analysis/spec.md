## MODIFIED Requirements

### Requirement: Motion sorts each tile into stationary, changing or flowing

Each tile SHALL be stationary, changing or flowing by the light-dark flips of its pattern pixels
and the moves of their stripes' ends within the last 0.5 s, as the section "Motion" of the
pattern model specifies. Flowing tiles SHALL count toward no limit. A tile whose stripes move to
and fro SHALL be changing down to a move of one sample, and a stripe move alone SHALL NOT make a
tile flow, an interpretation that ADR 0179 records.

#### Scenario: Camera shake

- **WHEN** still stripes over 30.6% of the frame, which pass, are shaken by up to 1 or up to 5
  pixels each way in every frame
- **THEN** the video fails, because the pattern is changing and over 25%

#### Scenario: A pan across a fence

- **WHEN** a fence of boards and gaps of 18 pixels each over the whole frame pans at one period a
  second
- **THEN** the video passes with the warning for a flowing pattern

#### Scenario: A pan across boards much wider than the gaps

- **WHEN** a fence of boards of 24 pixels and gaps of 12 pans at one period a second
- **THEN** up to 34.2% of the frame is in changing tiles and the video fails, a known limit of
  the motion rule

#### Scenario: Coarse stripes that oscillate over a quarter of the frame

- **WHEN** upright or level stripes with a period of 120 pixels cover 888 by 584 pixels from
  column and row 106 of a 1920 by 1080 frame, 25.009% of it, or the same turned, and move to and
  fro by up to 5 pixels once every 10 frames
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline

#### Scenario: Stripes that oscillate by the least movement the detector sees

- **WHEN** upright or level stripes with a period of 20 or 120 pixels cover the same 25.009% and
  move to and fro by up to half a pixel each way once every 10 frames
- **THEN** the video fails under the four rule sets

#### Scenario: Oscillating stripes at or under a quarter of the frame

- **WHEN** upright or level stripes with a period of 20 or 120 pixels cover 760 by 682 pixels
  from column and row 106, 24.996% of a 1920 by 1080 frame, or the same turned, and move to and
  fro by up to half a pixel, 1 pixel or 5 pixels once every 10 frames
- **THEN** the video passes under the four rule sets
