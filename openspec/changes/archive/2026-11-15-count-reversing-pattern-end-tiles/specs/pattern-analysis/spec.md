## ADDED Requirements

### Requirement: A pattern's motion does not depend on where it lies against the tiles

A tile that holds only the first or last pixels of a pattern's stripes SHALL be changing when the
pattern reverses in contrast or oscillates, and SHALL stay flowing when the pattern drifts, as
the section "Motion" of the pattern model specifies. These are interpretations, recorded in
`docs/adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md` and
`docs/adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md`.

#### Scenario: The first tile column holds two columns of a reversing pattern

- **WHEN** upright stripes with a period of 20 pixels cover 804 by 645 pixels of a 1920 by 1080
  frame from column and row 110, 25.009% of it, and reverse in contrast every 8 frames
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline

#### Scenario: The last tile row holds two rows of a reversing pattern

- **WHEN** level stripes with a period of 20 pixels cover 888 by 584 pixels from column and row
  106, 25.009% of a 1920 by 1080 frame, and reverse in contrast every 8 frames
- **THEN** the video fails under the four rule sets

#### Scenario: An oscillating pattern off the tile edges

- **WHEN** upright or level stripes over 25.009% of a 1920 by 1080 frame, off the tile edges,
  move to and fro by up to 5 pixels once every 10 frames
- **THEN** the video fails under the four rule sets

#### Scenario: An oscillating pattern under 25% off the tile edges

- **WHEN** upright or level stripes cover 681 by 761 pixels from column and row 106, 24.992% of a
  1920 by 1080 frame, and move to and fro by up to 5 pixels once every 10 frames
- **THEN** the video passes under the four rule sets

#### Scenario: A drift whose end tiles hold two lines of its stripes

- **WHEN** stripes, upright, level or at 45 or 30 degrees, cover 1,604 by 852 pixels from column
  and row 110 of a 1920 by 1080 frame and drift either way at one period a second
- **THEN** the video passes under the four rule sets with the warning for a flowing pattern
