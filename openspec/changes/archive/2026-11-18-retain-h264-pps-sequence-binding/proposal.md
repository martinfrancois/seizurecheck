## Why

The H.264 frame-number reader follows a replacement SPS through an existing PPS, whereas the
pinned decoder retains the SPS associated with that PPS. It then reads a different number width.

## What Changes

Retain the resolved sequence description per PPS. Add packet-level regressions and preserve
existing file controls. Other cases of issue 27 and conservative count resets remain separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: retain each H.264 PPS's resolved sequence description across SPS replacements.

## Impact

Only the H.264 frame-number reader and its documentation/specification change. No dependency,
analysis-version, stored media or reference-verdict changes are needed.
