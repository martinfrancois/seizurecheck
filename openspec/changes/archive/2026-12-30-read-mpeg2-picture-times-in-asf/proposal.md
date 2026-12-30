# Proposal

## Why

The complete MPEG-2 video in [issue 1159](https://github.com/martinfrancois/seizurecheck/issues/1159)
gets a note about a missing frame. Its first picture stays on screen for 80 ms in the analysis.
The file gives it 40 ms.

## What Changes

Read the times of the ASF objects that hold MPEG-2 pictures. Keep gaps in those times.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding` uses the times of the pictures in ASF.

## Impact

Frame times affect the duration, empty slots and the intervals each rule set measures.
