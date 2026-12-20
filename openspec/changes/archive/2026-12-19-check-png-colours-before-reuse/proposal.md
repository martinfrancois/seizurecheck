## Why

A malformed colour chunk in the first frame can decide every frame of an animation.
FFmpeg also reads colour chunks after a separate default picture, so the profile on
the first frame can differ from the one named by the header.

## What Changes

Reject ambiguous descriptions before using their tags for the animation.

## Capabilities

### Modified Capabilities

- `decoding` checks colour chunks before trusting the first frame.

## Impact

These files get a refusal that names the offending chunk. A complete description
keeps the same measurements.
