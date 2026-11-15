## ADDED Requirements

### Requirement: A pattern's area does not depend on where it lies against the tiles

A tile that fails the coherence test only because it holds a pattern's last lines SHALL count
toward the pattern whose lines it continues, and SHALL NOT join two patterns into one, as the
pattern model specifies. This is an interpretation, recorded in
`docs/adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md`.

#### Scenario: The last tile row holds two rows of a changing pattern

- **WHEN** upright stripes with a period of 20 pixels cover 650 by 798 pixels of a 1920 by 1080
  frame from column and row 100, 25.01% of it, and reverse in contrast every 8 frames
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline

#### Scenario: A changing pattern on both sides of 25% off the tile edges

- **WHEN** reversing upright stripes cover 888 by 584 pixels from column and row 106, 25.009%
  of a 1920 by 1080 frame, or 681 by 761 pixels, 24.992%
- **THEN** the first fails under the four rule sets and the second passes

#### Scenario: A stationary pattern on both sides of 40% off the tile edges

- **WHEN** still stripes, upright, level or at 45 or 30 degrees, cover 1,428 by 581 pixels from
  column 110 and row 126, 40.011% of a 1920 by 1080 frame, or 1,556 by 533 pixels from column
  and row 110, 39.996%
- **THEN** the first fails under the four rule sets and the second passes

#### Scenario: An edge tile between two patterns

- **WHEN** a tile that holds the last lines of one pattern also lies beside a second pattern
- **THEN** its pixels count toward the pattern whose lines it holds, and the two stay separate
  patterns
