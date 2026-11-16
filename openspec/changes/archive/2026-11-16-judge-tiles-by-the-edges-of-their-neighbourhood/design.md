# Design

## What a pixel sees

`MotionWindow::push` has both frames' `MapPixel` of every pixel. A pattern pixel that kept its
polarity and direction, was the first sample of its stripe and no longer is, saw the edge before
it move back; one that was the last and no longer is saw the edge after it move forward. The
edge is rising when it leads from a dark to a light stripe along the line.

Per tile and frame the pixels add up, in `Seen`: the rising and falling edges that moved forward
and back along each of the four scan directions, the pixels that read a turn or an agreement
(below), and the pixels whose stripe has no end in reach. The directions count apart because
forward along the rows and forward along the diagonal from the top right to the bottom left
point to opposite sides of the screen.

## What a tile does

After the pixels of a frame are counted, `mark_edges` sums the moves of each tile and its
neighbours inside the frame, per direction, for rising and for falling edges. They agree on a
way when `(forward - back)^2 > 9 * (forward + back)`. Where they do not, the tile's own moves are
tested the same way. The tile keeps the way per direction and kind of edge, and sets its frame
of a turn when the way is the opposite of the one it kept. A tile with no pattern pixel forgets
its ways. The window keeps the moves of each frame per tile and their sums over its frames, and
`mark_edges` sets a tile's frame of agreement when the sums of the neighbourhood went one way,
or else those of the tile alone: along the direction that holds the most moves, rising and
falling edges together pass the sign test, and at most a quarter as many moved against the way
as with it (`AGAINST_SHARE`). A tile flows by the flips of the window, so the edges that must
move with them are counted over the window too.

## What a pixel reads

The marks of a frame exist only after its pixels are counted, so a pixel reads the marks up to
the frame before. It reads a turn from the tiles that hold the first sample of its stripe, the
sample before it, the last sample and the sample after it, while the frame after the mark lies
in the window, and an agreement from the same tiles when the mark is of the frame before,
because that mark already spans a window.

## The class

`MotionWindow::class` keeps `classify` and `stripes_turn`. A tile that is stationary or flowing
by them is changing when at least half of its pattern pixels read a turn. A stationary tile is
changing when half have no end in reach. A flowing tile is changing unless half read an
agreement.

## Cost

Per pattern pixel and frame: up to four look-ups of a tile's marks. Per tile and frame: up to
16 sign tests at the frame and two over the window. The state is 19 numbers per
tile at the newest frame and their sums over its neighbourhood, 16 sums of edge moves over the
window, two marks and eight ways per tile, and 16 edge moves per tile and frame of the window:
the window keeps the moves back and forward along each direction, of both kinds together, of
the neighbourhood and of the tile alone, because a flow counts the two kinds together. No
state per pixel is added, and no luminance is read.

## Determinism

The pixels are counted on the bands, each band into its own sums per tile, and the sums add up in
the order of the bands. The marks a pixel reads are those of the frame before and do not change
while the pixels are counted. The tiles are marked one after another from the sums of the frame,
which are complete by then, and no tile reads another tile's marks of the same frame. All values
are integers.
