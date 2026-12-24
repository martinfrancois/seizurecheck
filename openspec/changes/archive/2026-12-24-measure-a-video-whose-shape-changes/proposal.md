# Proposal

## Why

[Issue 924](https://github.com/martinfrancois/seizurecheck/issues/924): a browser recording of a resized window,
or a phone recording that turns, changes the shape of its picture partway. Players show it, and seizurecheck
gave it no verdict.

## What Changes

- Such a video is measured in frames of the shape of the screen. WCAG and Trace get each picture with its shape
  kept and black beside it, and the other rule sets get it stretched to fill the frame.
- The file is analysed once for each of the two ways that the selected rule sets need.
- A screen given by its diagonal leaves its shape open, so the video then gets no verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the error for another shape, and frames that hold pictures of several shapes.
- `command-line`: a new requirement on a picture shape that changes partway.

## Impact

The size code of the decoder, the run of the command and its interpretations. A video whose shape stays the same
is read as before.
