# Proposal

## Why

[Issue 885](https://github.com/martinfrancois/seizurecheck/issues/885): an animated lossy WebP or an
AVIF without colour tags was measured as television, because it stores Y'CbCr. Its format and the
browsers read it as sRGB. ITU-R, NHK/JBA, WCAG and Trace measure dark greys of television darker than
that, so a flash between black and dark grey passed them that failed in the lossless twin of the file.
Ofcom and ISO 9241-391 measure them lighter, so they counted a flash that a browser shows with less light.

## What Changes

- An animated image without colour tags is read as sRGB whichever way its samples are stored.
- The report's interpretation says that the rule for animated images filled the properties in.
- The analysis version of every rule set goes up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirement on missing colour tags tells animated images from video.

## Impact

`describe` in `crates/seizurecheck-decode/src/colour.rs` takes whether the file is an image. Video
files and single pictures keep the rule they had.
