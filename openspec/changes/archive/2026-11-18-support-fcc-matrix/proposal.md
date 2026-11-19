## Why

The decoder refuses FCC matrix code 4 even though H.273 defines its conversion completely.
Issue 15 includes this refusal among several independent colour descriptions.

## What Changes

- Add FCC conversion with luma weights 0.30, 0.59 and 0.11.
- Keep supported stated primaries, transfer and range independent.
- Refuse FCC without stated primaries because its historical primary set is unsupported.
- Keep every other unsupported tag refused. Issue 15 remains broader.

## Capabilities

### New Capabilities

### Modified Capabilities

- `decoding`: accept FCC with supported stated primaries; narrow missing-primary inference.
- `photometry`: convert FCC code values using its own weights.
- `frame-input`: allow FCC for planar Y'CbCr frames.

## Impact

The core matrix enum, integer conversion and decoder tag mapping change. Generated fixtures
and public API regressions cover metadata, samples, conversion and luminance. No dependency,
transfer function or primary set is added. Previously readable files retain their results.
