# Design

ADR 0622 holds the decision and its reasons.

The decoder keeps each picture as it is stored, with its stored size, until it hands it out. `VideoFile` makes a
frame of it that is like all others. `PresentedVideo` takes the stored picture instead and lets the field model make
its two fields. It then brings each field to the size and the colours of the frames with the same function.

The command makes a list of the ways in which it reads the frames and goes through the same list for the fields.
