# Spec Delta

## MODIFIED Requirements

### Requirement: The words of the interpretation claim no cause

The words of `motion-counts-as-flashing` SHALL say that motion, areas that flash in opposite
directions, lights that are lit in turn and noise make balanced transitions, that seizurecheck counts
them all as flashing, that the verdict is a fail either way, that a failure from motion alone may
be a false alarm, that flashing is real where an area lights up and goes dark in place, and that
the still frames show which it is. They SHALL NOT say that a failure is motion. Refer to ADR 0158,
0166 and 0289.

#### Scenario: The words

- **WHEN** a failure names `motion-counts-as-flashing`
- **THEN** its words name motion, areas that flash in opposite directions, lights that are lit in
  turn and noise, the verdict, and the still frames
- **AND** they say "Where motion alone made them, the failure may be a false alarm. Where an area
  lights up and goes dark in place, the flashing is real."
- **AND** they do not say that the failure is motion

#### Scenario: Words that flash against their background

- **WHEN** a checkerboard of 4 pixel squares fills a frame of 240 by 135 and swaps black and
  white every two frames for 40 frames, so that each square turns the other way from the squares
  next to it, and the video is checked against ITU-R BT.1702-3
- **THEN** the failure from frame 14 to frame 39 has 421,200 transitions, all of them balanced,
  and names `motion-counts-as-flashing`
- **AND** with squares of 2 pixels on a frame of 480 by 270 for 60 frames, each failure for
  luminance flashes under every rule set has all of its transitions balanced and names the
  interpretation
