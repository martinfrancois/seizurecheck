# Proposal

## Why

[Issue 934](https://github.com/martinfrancois/seizurecheck/issues/934): a video with an ICC profile was
measured as one without colours, and the report said so.

## What Changes

- An MP4 or MOV video with a recognised ICC profile is measured with the colours of the profile.
- One with another profile, two profiles, or colour tags that differ from the profile gets no verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the ICC profile of a video.

## Impact

The reading of the `colr` box in the decoder. A video without a profile keeps its verdict.
