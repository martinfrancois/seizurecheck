## Context

A packetised elementary stream (PES) packet has one presentation time for the
first picture that starts in it. FFmpeg reports no time for the following
pictures when timestamp filling is off.

## Goals

Measure each field for interlaced MPEG-2 frame pictures in a program stream.
Keep the frame pass independent of the field clock.

## Decisions

Read the sequence period, group boundary, coding type and temporal reference
from the existing MPEG syntax reader. The first timestamp anchors the sequence.
Derive each picture's place in display order and compare every later timestamp
with that position. A B picture takes the next place before the pending reference
picture. Compare the decoder's output against the same schedule.

## Risks

A packet without a stated start leaves the clock unproved. A cut that moves
a reference picture out of order also stops the clock. Keep the reason and the
results already measured when either happens. Test both cases alongside the
strobe and a control whose pictures span four packets.
