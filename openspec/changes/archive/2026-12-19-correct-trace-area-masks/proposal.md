## Why

Four masks used for WCAG tests covered too little of the test window. Trace corrected
them upstream. [Issue 731](https://github.com/martinfrancois/seizurecheck/issues/731)
tracks their effect on the reference results.

## What Changes

Use the corrected inputs, retire the four D2 exceptions and update the recorded results.
The CSV expectations and the analysis rules stay unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis` records the new WCAG agreement count.

## Impact

The test generator, reference tests and documentation use the corrected inputs.
