# Design

`map_pixel` in `frame_map.rs` counts a pixel toward the tile's `dd` when it has a chain of 2 or
more pairs along both diagonals with close periods. `diagonal_period` now finds that chain for one
diagonal: on the pixel's own line, or else on the line through the pixel to its left, or else to
its right, within the frame. The chains of every line of the band are in `Chains` already, so the
lookup reads two more samples and needs no new pass. Rows and columns keep reading the pixel's own
line.

The pixel beside lies on the next line of the same diagonal, 0.71 pixels away, closer than the
next sample of the pixel's own line at 1.41 pixels. ADR 0209 has the reason, the options measured
and the effect on the synthetic set.
