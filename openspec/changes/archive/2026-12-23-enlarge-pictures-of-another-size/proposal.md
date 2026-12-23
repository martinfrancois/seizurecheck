# Proposal

## Why

[Issue 475](https://github.com/martinfrancois/seizurecheck/issues/475): a video whose picture size changes
partway got no verdict. Recordings of a live stream that switches its quality are such files, and players
show them.

## What Changes

- Every picture is enlarged to the size of the largest one, and the report says how many were.
- A change of the shape of the picture, of the size of interlaced video, or of the height that decides the
  colours of a video without tags still gives no verdict, each with a reason that says so.
- No analysis version goes up, because these files had no verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: what a picture of another size gives.
- `command-line`: at which size such a video is analysed.

## Impact

`VideoFile` gets the option `picture_size`, the method `largest_picture` and the error `LargerPicture`. The
command starts the analysis again at the size of the largest picture.
