# Design

`level.rs` takes the level of a pattern pixel's stripe: the mean luminance of the stripe's
samples along the pixel's primary direction, without the sample at each end. The pixels of one
stripe along one line share it, so each band keeps the levels of its last two rows by column, and
a pixel whose neighbour one sample back along the line lies on the same stripe takes that
neighbour's level instead of summing the stripe again.

`count_band` in `motion.rs` gives each pixel a track: the level at its stripe's last step, that
step's frame and its way. `follow` resets the track when the pixel did not keep its stripe (the
same polarity and direction, each end within a sample) and counts `PULSED` when the level steps
by the critical difference against the way of a step still in the window. `classify` adds
`PULSED` to `RETURNED` for the flashing share, and `mark_edges` marks a turn in a tile where that
share pulsed, so the pixels whose stripes end there read it. The detector passes the frame's
luminance and its critical difference to the motion stage.

ADR 0226 has the reason and the counts.
