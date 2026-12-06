## Why

The decoder refuses 4:1:1, 4:1:0 and 4:4:0 video because the core frame has no representation
for those chroma layouts. This excludes 525-line DV chroma and other archival material.
[Issue 14](https://github.com/martinfrancois/seizurecheck/issues/14) requests support.

## What Changes

Add the three chroma layouts to the core frame and map FFmpeg descriptors to them. Preserve
stored samples and use the existing sample-repetition rule through conversion and photometry.
Round plane dimensions up independently, including incomplete edge blocks.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `frame-input`: three additional planar Y'CbCr layouts and their plane sizes.
- `photometry`: repeat chroma over the new layouts' blocks.
- `decoding`: read those layouts without resampling.

## Impact

Core frame types, decoder layout mapping, tests and documentation change. No codec, container,
colour conversion formula, report schema or analysis rule changes.
