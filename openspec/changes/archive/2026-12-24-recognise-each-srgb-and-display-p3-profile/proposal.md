# Proposal

## Why

[Issue 935](https://github.com/martinfrancois/seizurecheck/issues/935): only two exact ICC profiles were
recognised, so a file with the usual sRGB or Display P3 profile of another program got no verdict.

## What Changes

- An ICC profile is recognised by its primaries and curves, within a small tolerance.
- PNG, animated WebP, AVIF, MP4 and MOV files with such a profile get a verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement says which profiles are recognised, and the requirements on embedded profiles
  point to it.

## Impact

The reading of ICC profiles in the decoder, which now uses the crate `libm`. No verdict changes, and more files get
one.
