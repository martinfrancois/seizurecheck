# Proposal

## Why

[Issue 502](https://github.com/martinfrancois/seizurecheck/issues/502) shows that an HEVC
copy can lose its Dolby Vision configuration while keeping the metadata on its frames. For
profile 5 the coded pictures need reshaping before display. Measuring them as untagged video
gives a verdict on pictures a player does not show.

## What Changes

Refuse an HEVC frame whose metadata indicates Dolby Vision profile 5 when the stream has
no configuration. Keep reading the HDR10, HLG and SDR base layers that players can show.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding` checks the metadata on each such frame before returning it.

## Impact

The decoder returns `DecodeError::NotRead`. The command gives no verdict and exits with
code 2. Analysis of the files the decoder still reads stays the same.
