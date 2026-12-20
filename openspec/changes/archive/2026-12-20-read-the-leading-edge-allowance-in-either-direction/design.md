## Context

Each counting stage keeps a ring of runs per pixel. Ofcom's stages also keep the newest close pair of
leading edges per direction, with close meaning fewer than 9 frames apart. A pixel left the flash
area under `nine-frames-are-360-ms` when either direction had no such pair, which mixed the measure
with the direction. ITU-R's stages kept nothing.

## Goals / Non-Goals

**Goals:** a failure that the allowance in either direction would remove names the
interpretation it rests on; the time is exact at every frame rate and on variable frame times;
the verdict stays the stricter one; no work on pixels below the count.

**Non-Goals:** a pass for such flashes; a change in what the count does.

## Decisions

- Close means less than the rule set's time apart on the frames' times. On a failing frame the clock
  gives, for each frame of the counting window, the oldest frame less than that time before it. Times
  rounded to milliseconds don't make 8 frames at 24 frames per second reach 334 ms.
- With eight runs in the window both directions hold a close pair, because three times 334 ms is more
  than a second. With seven, the three runs in the direction of the second newest decide.
- A ring of seven places can't tell seven runs from eight, so a stage copies the last place of each
  block that has a pixel over the count before a frame is recorded, and keeps the runs the frame
  drops.
- Batches keep comparing 9 frames. They end before a count can fail where 9 frames do not last as
  long as the times asked for.
- ITU-R and Ofcom keep their shared stages, and Ofcom's plane of close pairs answers for the 9 frames
  of the video.

## Risks / Trade-offs

- A failing frame takes one more pass over the pixels over the count per time asked for.
- Videos of fewer than 24 frames per second, or with variable frame times and at most 26 frames a
  second, can lose their batches at a failure or near one, some of them for the rest of the video.
