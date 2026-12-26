# Proposal

## Why

[Issue 1054](https://github.com/martinfrancois/seizurecheck/issues/1054): the fields of interlaced ProRes and Canopus HQ,
HQA and HQX video in MXF were not measured, because FFmpeg gives no average frame rate for it. A strobe that lights one
field of each frame passed with a note.

## What Changes

- Where FFmpeg gives no average frame rate for an MXF track, the field model takes the one the picture descriptor states.
- The field model measures Canopus HQ, HQA and HQX in MXF too.
- The analysis version of every rule set goes up by one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `field-presentation`: where the frame rate of an MXF track comes from, and Canopus video in MXF.

## Impact

One more item of the MXF descriptor in the decoder. Files FFmpeg gives an average for are measured as before.
