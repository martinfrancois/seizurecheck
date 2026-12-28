# Design

## Context

The two rule sets find the same pattern in most frames, so NHK/JBA keeps no record of the motion of
its own while both count the same steps of the light. In the frame where only NHK/JBA counts a step,
it copies ITU-R's record and counts the pulses of that frame again.

Two things follow from these counts: the marks that say which tiles pulse, and how many pixels
read such a mark at the ends of their stripes. Neither was made again. A tile inside a dark stripe
that doesn't pulse has no other way to learn that the pattern does. In that frame it stayed
stationary, and only the light stripes counted as changing. The other way round, a pulse that only
ITU-R counts kept its marks for NHK/JBA.

## Goals / Non-Goals

Give NHK/JBA the marks and the readings it has alone. Do no more work in any other frame.

## Decisions

After the new count, NHK/JBA marks the tiles that pulse and lets the pixels read the marks again.
Both go through the functions that make them in every frame.

The marks of ITU-R's pulses in that frame go first. ITU-R can count a step that NHK/JBA doesn't: a
stripe two samples wide has no level where the two differ critically (ADR 0239). Samples of 165 and
200 cd/m² do so for NHK/JBA only. The motion stage keeps the marks from before the pulses of a frame
where the two disagree. The marks for movement don't depend on the light and are the same for both.

Frames too far back to be read keep no counters. They get no marks from the counts, as before.

Copying the record before the frame and scanning the frame again was the alternative. It repeats
all of the frame's work on motion.

The other place where NHK/JBA leaves the shared record, a repeated picture, sets levels only and
counts no pulse. Its marks need no repair.

## Risks / Trade-offs

The frame in which the two part takes a copy of the marks and one more reading of them.
