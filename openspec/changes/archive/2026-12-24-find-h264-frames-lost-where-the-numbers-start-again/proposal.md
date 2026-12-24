# Proposal

## Why

[Issue 942](https://github.com/martinfrancois/seizurecheck/issues/942): H.264 frames lost where the frame numbers
start again went unnoticed, and the file got a verdict on the frames that are left.

## What Changes

- The frame numbers 0 and 1 show a missing frame like any other number.
- The pictures after one that marks every earlier picture as unused count on from 0.
- Slices of a redundant picture, which FFmpeg passes over, do not count as pictures. One that states another number
  than the picture before it shows a missing frame.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirements on the frame numbers of an H.264 stream.

## Impact

The reader of H.264 slice headers. Damaged files lose their verdict. No other verdict changes.
