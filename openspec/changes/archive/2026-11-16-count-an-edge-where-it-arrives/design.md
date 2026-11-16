# Design

`see` in `motion.rs` counts an edge move at the pixel the edge left: the last pixel of the stripe
that grew, which kept its polarity and its primary direction and was at an end of its stripe in
the frame before. It now also counts the move at the pixel the edge arrived at, the first pixel
of the stripe that shrank, but only when the pixel the edge left is a pattern pixel in both
frames, found along the line's direction before and along the direction at right angles after
(`Direction::across`). That pixel lies one sample past the old end of the arriving pixel's
stripe, so `count_band` hands `see` a test for the sample that many steps along the line. Each
move still counts once: where the pixel the edge left can tell, it does, and the pixel it
arrived at stays silent.

ADR 0218 has the reason and the counts.
