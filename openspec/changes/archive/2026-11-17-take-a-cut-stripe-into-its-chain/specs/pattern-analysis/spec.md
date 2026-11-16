## ADDED Requirements

### Requirement: A stripe that the side of a pattern cuts joins its chain

A chain SHALL take, at each end, one stripe that the side of a pattern cuts to any width no wider
than its neighbour of the same sense, whatever the tolerance of 3/8 says of its period, and the
stripe SHALL count toward the chain's area and not toward its pairs, mean period or evenness.
The frame's edges keep their own rule. ADR 0219 records this interpretation.

#### Scenario: A stripe that the side of a pattern cuts

- **WHEN** upright stripes with a period of 120 pixels cover 888 by 584 pixels of a 1920 by 1080
  frame from column and row 106, 25.009% of it, so that the side of the rectangle cuts the first
  stripe to 15 pixels, and move to and fro by a pixel each way once a second, or the same turned
  to level stripes
- **THEN** the video fails under the four rule sets, because the stripe cut to 14 pixels stays
  part of the pattern
