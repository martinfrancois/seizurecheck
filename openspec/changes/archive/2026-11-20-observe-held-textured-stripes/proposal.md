## Why

In [issue 298](https://github.com/martinfrancois/seizurecheck/issues/298), single-pixel grain breaks the scan chains inside stationary stripes. All four pattern rules pass although every sample in a light stripe exceeds every sample in its dark neighbours by the critical difference.

## What Changes

Measure the full luminance range of each upright or level stripe in a repeated frame. Count the full-frame stationary pattern when the equal-width stripes form complete pairs in the band and every dark sample meets the contrast rule against the dimmest sample in each neighbouring light stripe. Raise the four pattern analysis versions.

## Capabilities

### Modified Capabilities

- `pattern-analysis`

## Impact

The reported frame span, area and stripe count cover the held picture. The native scans still measure motion and other patterns.
