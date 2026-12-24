# Design

## Context

ITU-R BT.1702-3 and NHK/JBA differ in one number: for ITU-R the darker stripes of a pattern have
to be below 160 cd/m². One pattern detector serves both as long as the brightness seen in the video
so far cannot separate them. At the first frame that can, NHK/JBA gets a copy of it.

The first pass over a video notes for each rule set which frames have no pattern. The second pass
reads this note into the detector before each frame and skips the search. The copy was made after
the note was read, so NHK/JBA got ITU-R's note for the very frame in which bright stripes appear.
It searched nothing there. The frames after it repeat the picture and keep the result of the
frame before, so the stripes appeared too late or never.

## Decisions

The copy starts without the note and searches the frame. This costs one search for each part of
the video that is analysed by itself.

Giving the copy NHK/JBA's own note was the alternative. It saves that one search, but every place
that reads the notes would have to pass them on.

### The other state in the copy

Everything else in the copy describes frames in which the two rule sets agree, or is written again
before it is read. `key` is set in the copy, and both ask for the same pair counts.
