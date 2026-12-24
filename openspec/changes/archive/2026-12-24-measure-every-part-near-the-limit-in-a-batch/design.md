# Design

## Context

The warning of extended flashing needs the area of the pixels with four runs or more in a second.
A batch looks a tile of the picture up only when some run reached that place in the window. The
bit-sliced layout, for widths that are a multiple of 64, reports runs from the sixth place on,
because its other readers need no more. A tile that got its fourth run inside the batch was left
out.

## Decisions

A batch looks every bit-sliced tile up at the frames that may be near the limit. The look-up reads
the counts of the current frame, so it needs no earlier report.

Reporting the lower places too was the alternative. It adds work to each recorded block of every
video, and only the frames that may be near the limit need it.

## Risks / Trade-offs

More look-ups at the frames that may be near the limit, and only where a second holds fewer than
24 frames.
