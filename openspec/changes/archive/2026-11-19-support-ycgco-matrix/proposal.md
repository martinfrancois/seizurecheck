## Why

Issue 15 includes YCgCo matrix code 8 among refused colour descriptions. H.273 defines its
equal-depth inverse independently of the primary set and transfer function.

## What Changes

- Accept equal-depth YCgCo with supported stated primaries.
- Convert samples with the exact integer inverse and code-limit clipping in H.273 V4 section 8.3.
- Keep transfer and range independent and refuse absent primaries.
- Preserve existing readable inputs, original fixture bytes and reference expectations.

## Capabilities

### New Capabilities

### Modified Capabilities

- `photometry`: exact equal-depth YCgCo conversion.
- `decoding`: map YCgCo with supported stated primaries.
- `frame-input`: accept YCgCo for planar components.

## Impact

Core conversion, decoder metadata and command report mapping change. No new primary set,
transfer function, dependency or heuristic is introduced. Reversible unequal-depth variants
remain outside the frame model. Issue 15 remains open for the other descriptions.
