# Design

## A flip that keeps both ends of its stripe

`flip` in `motion.rs` already has both frames' `MapPixel` of a pixel, and a flip needs the same
primary direction in both. The frame map holds `to_start` and `to_end` per pixel for that
direction, capped at 255. When both are equal in both frames, the flip is deep. That is two byte
comparisons per flip and no new state.

## The tile ahead

`MotionWindow` already sums, per tile and direction, the back and forward flips of the window
before it sorts the tiles. Sorting reads those sums only. For a tile that the per-tile test calls
flowing, the sort finds the main direction, takes the side with more flips as "with", and looks
up the next tile along that direction's scan step, forward along the line for a tile whose flips
are mostly back and back along the line otherwise. `Direction::along` gives the step of a scan
line in tile columns and rows, and `Tiles::beside` the tile at that step, or none at the frame's
edge; `Tiles::neighbours` uses the same lookup. The tile is changing when the against flips of
both tiles, added, are more than a quarter of their with flips, added: `AGAINST_SHARE`, the share
the per-tile test already uses.

## Cost

Two comparisons per flip, and for each flowing tile one more tile's sums read once per frame.
The sort runs once per frame over about 8,000 tiles at 1920 x 1080.

## Determinism

The sums of a window are complete before any tile is sorted, and the rule reads sums only, not
the classes of other tiles, so the order of the tiles and the number of threads change no result.
All values are integer counts.
