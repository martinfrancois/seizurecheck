# Design

## Where the rule lives

`frame_map::build` already sums the counts of both tile tests per tile, in band order, and then
decides per tile. The edge rule is a third step on those sums: each tile gets a role, `Pattern`,
`Edge(i)` or `Dropped`, where `i` is the entry of the eight neighbours, in a fixed order, that it
is the edge of. A tile is an edge when it fails the coherence test, is not two-directional, and
its two coherence counts added to those of a neighbour with the role `Pattern` and a pixel in
the band pass the test. Of the neighbours that qualify, it is the edge of the one that most of
its pixels continue: while it maps a pixel, the frame map also looks at the neighbour across the
stripe on the line before, and when that one agrees and lies in another tile, it counts the
pixel for that tile. On a tie the first of left, right, above, below, then the four corners
wins. The pixels of a `Dropped` tile lose their pair count as before; those of an edge tile
keep it, so the time on screen and the motion of their own tile see them as pattern pixels.

## The area

`area::find` takes the roles. The flood fill starts from `Pattern` tiles, joins `Pattern` tiles
that share a side, as before, and from a `Pattern` tile takes in each neighbour whose role is
`Edge` pointing back at it. An edge tile takes no tile in, so it ends the fill on its side and
never joins two patterns. Sums are integer additions, minimums and maximums, so the order of the
fill changes no result.

## Cost

One more look at a chain sample per pixel, for the line before; one more pass over the tiles of
a frame, about 8,000 at 1920 x 1080, with at most eight block tests for each tile that failed
the coherence test; eight counts more per tile; and the roles held per detector: one byte and a
tag per tile.

## Determinism

The block test uses the counts the bands already summed in band order. Roles depend on those
counts and the fixed order of the neighbours only, so the result is the same for every number
of threads.
