# Design

## Context

A counter keeps the runs of the counting window. Batches start with the first colour of a video,
and at a width that is a multiple of 64 each counter then changes to a bit-sliced layout. This
layout keeps the runs of each frame as bits and takes the start of the counting window over from
the packed layout.

The packed layout moves that start only when it counts a frame with a transition. After a still
picture the start was seconds old. The runs since then came over as if they were in the window,
and since the next frames move the window only forward from where it really is, nothing took them
out again.

## Decisions

A counter moves its window to the first frame of the batch before it changes the layout. A counter
that still waits to decide on an earlier frame, as with the synchrony gate, moves it only to the
window of that frame.

Moving the window at every frame was the alternative. It costs each still frame a little, and only
the change of the layout reads the start in between.

Debug assertions check that the bits hold every frame a batch asks about.

## Risks / Trade-offs

None known.
