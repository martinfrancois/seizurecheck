# Proposal

## Why

Matrix code 10 currently prevents analysis of BT.2020 constant-luminance video.
Its nonlinear inverse is defined by H.273 V4 section 8.3. Treating it as the existing
non-constant matrix would measure different colours. This addresses part of
[issue 15](https://github.com/martinfrancois/seizurecheck/issues/15).

## What Changes

Accept matrix 10 with explicitly stated transfer codes 1, 6, 14 or 15. Convert it
through their shared smooth transfer curve, retaining the frame's depth and range.
Keep supported primaries independent and preserve source samples. Refuse a missing
or unsupported reconstruction curve before analysis.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: validate the exact constant-luminance transfer before grouping SDR tags.
- `photometry`: reconstruct constant-luminance RGB with deterministic integer lookups.
- `frame-input`: reject incompatible constant-luminance display-transfer descriptions.

## Impact

Core colour/conversion/frame APIs, decoder colour tags, report mapping, generated
fixtures, and colour documentation. No existing matrix conversion changes. No new
dependency is needed. Other reconstruction curves and ICtCp remain separate work.
