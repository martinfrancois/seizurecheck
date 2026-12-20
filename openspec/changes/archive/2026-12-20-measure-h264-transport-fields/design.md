## Context

The H.264 recording and its MP4 copy decode to identical pictures. Every picture in
the recording has a PES timestamp. The demuxer delivers B pictures out of display
order, so a packet count does not identify the next displayed picture.

## Goals / Non-goals

Admit interlaced H.264 frame pictures with their own times and a supported raster.
Keep frame analysis and the other containers unchanged. Separately coded fields,
a missing time, and a guessed rate cannot establish the interval.

## Decisions

Keep the declared raster and the duration of two clock ticks on the active H.264
sequence. Match the packet time to the decoded picture by timestamp, as for MPEG-2.
The field model checks the order and duration in display order. It uses the decoder's
field flags, as for H.264 in MP4. See ADR 0425.

## Risks / Trade-offs

A missing or inconsistent time stops field measurement. The report must explain
the stop and retain any earlier failure. A reader that matches every Rust interval
origin needs a new arm for H.264 timing.
