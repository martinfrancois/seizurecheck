## Context

FFmpeg keeps the sequence description a picture set bound. OpenH264 can show a different
rectangle when a later sequence reuses the same number.

## Goals / Non-Goals

Stop a verdict on a disputed picture. Retain existing checks for gaps and size changes.
Do not infer missing headers or try to choose the intended player.

## Decisions

Compare the edges in luma samples at the slice. Keep the conflict for the rest of its
packet. Read the crop even when the sequence has no timing information.

## Risks / Trade-offs

Some players agree with FFmpeg. Requiring agreement on the visible area can refuse a
file meant for one of those players.
