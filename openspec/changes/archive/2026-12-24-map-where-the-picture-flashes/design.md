## Approach

A counting stage holds a `Tally` when the caller asked for maps. Each path that hands transitions
to the count also hands them to the tally, in the form the path has: one per pixel, packed bits or a
sparse list. The tally keeps the last transitions of 64 pixels in a few words, so it finds the start
of a run of changes in one direction with bit operations. The bands of the picture are worked on by
the threads that count them.

At the end each rule set takes the largest number per cell over the countings its verdict rests on.
The report joins the maps of several displays and of frames and fields the same way.

The command takes the still of the first failure listed as the frame of the maps. For a video
without a failure the first pass scales down and keeps the frame in the middle, by the length the
file states.

## Risks

The map adds work and memory to every run that writes a report. ADR 0591 has the measurements, and
the memory estimate of the command counts it.
