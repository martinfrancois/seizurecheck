# Design

## A stripe move

`MotionWindow::push` already has both frames' `MapPixel` of every pixel. For a pixel that is a
pattern pixel in both frames with the same primary direction and polarity, the change of
`to_start` and `to_end` says how far the start and the end of its stripe moved along the line.
Each pixel keeps the two sums since its last stripe move, two `i8`, in a vector the size of the
frame. Once both sums are non-zero the stripe moved, with the same sign, or changed width, with
opposite signs, and the sums go back to 0. When one sum is non-zero and the sample past the other
end of the stripe lies outside the frame or holds no pattern pixel, that end is the end of the
pattern, and the stripe moved. A frame in which the pixel is no pattern pixel, flips or changes
direction sets the sums to 0.

The moves are counted per tile and direction with the side of a flip, beside the flips: a stripe
that moved forward counts as back, because a drift forward makes back flips. Stripe moves of both
ends and changes of width are counted per tile.

## The class

`MotionWindow::class` reads the sums of the window only. A tile that `classify` calls stationary
or flowing is changing when `stripes_turn` holds: flips and stripe moves together are at least
`MOVED_SHARE` of the pattern pixels, the side with fewer of them in the main direction is more
than `AGAINST_SHARE` of the other, and changes of width are at most `AGAINST_SHARE` of the moves
of both ends. These are the shares the flow test already uses; the rule adds no number.

## Cost

Per pixel and frame, one comparison of the two `MapPixel`, two additions and a check of the sums;
the look-up past the other end only when one sum is non-zero. The state is two bytes per pixel,
16.6 MB at 3840 x 2160 per pattern detector, and ten more counters per tile and frame of the
window.

## Determinism

All values are integer counts. The sums of a window are complete before any tile is sorted, and
the rule reads no other tile's class, so the order of the tiles and the number of threads change
no result.
