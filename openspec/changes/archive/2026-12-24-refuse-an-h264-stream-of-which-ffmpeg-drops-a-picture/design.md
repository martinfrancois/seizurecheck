# Design

## Context

FFmpeg logs a dropped picture only for debugging. seizurecheck's log callback gets every line, and the
reader of the H.264 slice headers already follows an order count that starts again near the start of a
recording.

## Goals / Non-Goals

No verdict misses a picture that FFmpeg dropped. Putting pictures in order without FFmpeg is out of scope.

## Decisions

Open the H.264 decoder with `strict`, so that it holds back what the level allows where the stream states
nothing. End the decoding at the line for a dropped picture, and where the reader finds a restart of the
order count that FFmpeg misplaces. Do the same at the line for a picture that comes 16 or more places late,
and where the frame numbers that decide the order skip the 0 they start again from. The reader knows from the same
operation which number the second field of a frame must have.

## Risks / Trade-offs

Some valid streams that start their order count again are refused though FFmpeg returns them whole.
