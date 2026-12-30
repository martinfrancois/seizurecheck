# Design

## Context

The ASF packet walk already assembles one object at a time. A picture can span packets.
An object of MPEG-2 zero stuffing can share the time of the picture after it.

## Goals / Non-Goals

Use the stored intervals, including a gap. Keep the existing check for pictures FFmpeg
skips. Leave the grid that counts empty slots and the timing of other codecs alone.

## Decisions

Take the time from the first fragment and keep it only once the complete object yields
a picture. Subtract the preroll in milliseconds. Apply increasing times to frames in
display order. The B pictures in the nine-picture example come after a P picture in
the file and before it on screen.

## Risks / Trade-offs

A partial list could move all later frames. Discard the whole list if a picture lacks
a time, the times fail to rise or the storage bound is reached. Keep the picture count
in each case.

The times follow the order of the file. B pictures are shown in another order, and a cut can
start with pictures that are left out. Even steps hold there all the same. Discard uneven
times unless the video starts with an I picture after a sequence header and has no B picture.

A frame can be stored as two field pictures with a time each. Discard the whole list then.
