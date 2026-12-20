# Proposal

## Why

[Issue 469](https://github.com/martinfrancois/seizurecheck/issues/469) shows that fine vertical
stripes of HDV, 1440 by 1080 pixels of 4:3, pass every pattern rule, while a player shows them
stretched to 1920 by 1080, inside the band, and the same picture with square pixels fails. The
analysis measured the stored pixels as square ones, so the band of the pattern rules and the
windows of WCAG and Trace came from a shape no viewer sees.

## What Changes

- **BREAKING** Stretch every frame to square pixels before the turn, by repeating whole stored
  columns for pixels wider than square and whole rows for narrower ones. No sample changes. The
  verdicts of files with pixels that are not square change, and every rule set's analysis version
  rises.
- Read the pixel shape as FFmpeg's player reads it: the container's, or else the stream's.
- **BREAKING** A file whose pixel shape stretches the picture more than 4 times gets no verdict
  and exits with code 2.
- **BREAKING** A PNG, APNG, JPEG or GIF whose header alone states pixels that are not square gets
  no verdict and exits with code 2: web browsers show such pictures with square pixels, while the
  `ffmpeg` program stretches them, a PNG or a JPEG the wrong way.
- The field model measures the fields of an interlaced file at the size shown.
- The interpretation `picture-stretched-to-square-pixels` replaces `pixel-shape-not-applied`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding` reads the pixel shape as FFmpeg's player does and makes the pixels square.
- `command-line` lists the new interpretation and refuses a far pixel shape and a shape that only
  a picture header states.

## Impact

`PresentedVideo` yields frames of the size `VideoInfo::shown_size` gives, which the memory
estimate uses. Reports of files with pixels that are not square change: their windows, bands,
places and still frames are those of the picture as shown.
